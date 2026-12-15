"""Runs the language measurements and appends one JSON line per program run.

Every record carries the start time, the `uptime` line taken just before the run,
the core count, the exact command, the wall time and the child CPU time.
"""

import argparse
import datetime
import json
import os
import resource
import subprocess
import sys
import time
from pathlib import Path

GAMES_ARGS = ["--games", "20000", "--seed", "1"]
CLONE_ARGS = ["--games", "200", "--seed", "1", "--every", "10", "--reps", "100"]
PYSTEP_ARGS = ["--games", "5000", "--seed", "1"]

PY_GC_OFF_CLONE = (
    "import gc, sys; gc.disable(); "
    "from dominion_proto.cli import bench_clone; bench_clone(sys.argv[1:])"
)

MICRO = r"""
import json, random, statistics, timeit
N = 1_000_000
legal = tuple(range(7))
env = {
    "legal": legal,
    "randrange": random.Random(1).randrange,
    "rnd": random.Random(1).random,
    "a": legal[3],
}
def ns(stmt):
    runs = timeit.repeat(stmt, globals=env, number=N, repeat=5)
    return round(statistics.median(runs) * 1e9 / N, 1)
print(json.dumps({
    "legal_len": len(legal),
    "empty_loop_ns": ns("pass"),
    "choose_randrange_ns": ns("legal[randrange(len(legal))]"),
    "choose_random_ns": ns("legal[int(rnd() * len(legal))]"),
    "legal_check_in_tuple_ns": ns("a in legal"),
}))
"""


def child_cpu():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime + r.ru_stime


def uptime():
    return subprocess.run(["uptime"], capture_output=True, text=True, check=True).stdout.strip()


class Harness:
    def __init__(self, args):
        self.out = Path(args.out)
        self.rust_bin = Path(args.rust_bin)
        self.rust_mi_bin = Path(args.rust_mimalloc_bin)
        self.rust_dir = Path(args.rust_dir)
        self.py = Path(args.python_venv) / "bin"
        self.rpy = Path(args.rust_venv) / "bin" / "python"
        self.bench = Path(__file__).resolve().parent

    def run(self, file, meta, cmd, stderr_to=None):
        up = uptime()
        started = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
        cpu0 = child_cpu()
        t0 = time.perf_counter()
        p = subprocess.run([str(c) for c in cmd], capture_output=True, text=True)
        wall = time.perf_counter() - t0
        cpu = child_cpu() - cpu0
        lines = p.stdout.strip().splitlines()
        try:
            result = json.loads(lines[-1])
        except (IndexError, json.JSONDecodeError):
            result = None
        rec = {
            **meta,
            "started": started,
            "uptime_before": up,
            "ncpu": os.cpu_count(),
            "cmd": [str(c) for c in cmd],
            "exit": p.returncode,
            "wall_s": round(wall, 3),
            "child_cpu_s": round(cpu, 3),
            "result": result,
        }
        if p.returncode != 0 or result is None:
            rec["stdout_tail"] = p.stdout[-2000:]
            rec["stderr_tail"] = p.stderr[-2000:]
        if stderr_to is not None:
            (self.out / stderr_to).write_text(p.stderr)
        with open(self.out / file, "a") as f:
            f.write(json.dumps(rec) + "\n")
        print(f"{meta.get('side', '')} {meta.get('program', '')} {meta.get('variant', '')}: "
              f"exit {p.returncode}, {wall:.2f} s", flush=True)
        return rec

    def must(self, rec):
        if rec["exit"] != 0 or rec["result"] is None:
            sys.exit(f"measurement failed: {' '.join(rec['cmd'])}")

    def env(self):
        def out(cmd, cwd=None):
            p = subprocess.run(cmd, capture_output=True, text=True, cwd=cwd)
            return (p.stdout + p.stderr).strip()

        py = str(self.py / "python")
        info = {
            "date": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
            "uptime": uptime(),
            "ncpu_os": os.cpu_count(),
            "hw_ncpu": out(["sysctl", "-n", "hw.ncpu"]),
            "cpu": out(["sysctl", "-n", "machdep.cpu.brand_string"]),
            "model": out(["sysctl", "-n", "hw.model"]),
            "memsize_bytes": out(["sysctl", "-n", "hw.memsize"]),
            "os": out(["sw_vers"]),
            "git_head": out(["git", "rev-parse", "HEAD"], cwd=self.bench),
            "rustc": out(["rustc", "-vV"]),
            "cargo": out(["cargo", "-V"]),
            "rust_release_profile": out(["sed", "-n", "/^\\[profile.release\\]/,/^$/p",
                                         str(self.rust_dir / "Cargo.toml")]),
            "python_prototype_interpreter": out([py, "-c",
                "import sys, sysconfig, gc, os; print(sys.version); print(os.path.realpath(sys.executable)); "
                "print('flags', sys.flags); print('gc', gc.isenabled(), gc.get_threshold()); "
                "print('config', sysconfig.get_config_var('CONFIG_ARGS'))"]),
            "rust_binding_interpreter": out([str(self.rpy), "-c",
                "import sys, os; print(sys.version); print(os.path.realpath(sys.executable))"]),
            "PYTHONOPTIMIZE": os.environ.get("PYTHONOPTIMIZE"),
            "uv": out(["uv", "--version"]),
        }
        (self.out / "env.json").write_text(json.dumps(info, indent=2) + "\n")

    def selfcheck(self):
        rec = self.run("selfcheck.jsonl", {"side": "rust", "program": "selfcheck"},
                       [self.rust_bin / "selfcheck", *GAMES_ARGS], stderr_to="selfcheck-rust.stderr.txt")
        self.must(rec)
        rec = self.run("selfcheck.jsonl", {"side": "python", "program": "selfcheck"},
                       [self.py / "selfcheck", *GAMES_ARGS])
        self.must(rec)

    def sanity(self):
        for seed in ("1", "2"):
            args = ["--games", "20000", "--seed", seed]
            self.must(self.run("sanity.jsonl", {"side": "rust", "program": "bench-games", "seed": seed},
                               [self.rust_bin / "bench-games", *args]))
            self.must(self.run("sanity.jsonl", {"side": "python", "program": "bench-games", "seed": seed},
                               [self.py / "bench-games", *args]))
        for seed in ("1", "2"):
            args = ["--games", "200", "--seed", seed, "--every", "10", "--reps", "100"]
            self.must(self.run("sanity.jsonl", {"side": "rust", "program": "bench-clone", "seed": seed},
                               [self.rust_bin / "bench-clone", *args]))
            self.must(self.run("sanity.jsonl", {"side": "python", "program": "bench-clone", "seed": seed},
                               [self.py / "bench-clone", *args]))
        counts = self.bench / "counts.py"
        self.must(self.run("sanity.jsonl", {"side": "python", "program": "counts"},
                           [self.py / "python", counts, "python", *GAMES_ARGS]))
        self.must(self.run("sanity.jsonl", {"side": "rust", "program": "counts"},
                           [self.py / "python", counts, "rust-selfcheck", self.out / "selfcheck-rust.stderr.txt"]))
        self.must(self.run("sanity.jsonl", {"side": "rust", "program": "counts-binding"},
                           [self.rpy, counts, "rust-binding", *PYSTEP_ARGS]))

    def series(self, rounds):
        rb, rm, py = self.rust_bin, self.rust_mi_bin, self.py
        pystep = self.rust_dir / "python" / "bench_pystep.py"
        plan = [
            ({"side": "rust", "program": "bench-games", "variant": "default"},
             [rb / "bench-games", *GAMES_ARGS]),
            ({"side": "python", "program": "bench-games", "variant": "default"},
             [py / "bench-games", *GAMES_ARGS]),
            ({"side": "rust", "program": "bench-clone", "variant": "default"},
             [rb / "bench-clone", *CLONE_ARGS]),
            ({"side": "python", "program": "bench-clone", "variant": "gc-on"},
             [py / "bench-clone", *CLONE_ARGS]),
            ({"side": "rust", "program": "bench-clone", "variant": "mimalloc"},
             [rm / "bench-clone", *CLONE_ARGS]),
            ({"side": "python", "program": "bench-clone", "variant": "gc-off"},
             [py / "python", "-c", PY_GC_OFF_CLONE, *CLONE_ARGS]),
            ({"side": "rust", "program": "bench-pystep", "variant": "binding"},
             [self.rpy, pystep, *PYSTEP_ARGS, "--native-baseline"]),
            ({"side": "python", "program": "bench-pystep", "variant": "default"},
             [py / "bench-pystep", *PYSTEP_ARGS]),
            ({"side": "rust", "program": "bench-games", "variant": "mimalloc"},
             [rm / "bench-games", *GAMES_ARGS]),
            ({"side": "python", "program": "micro", "variant": "default"},
             [py / "python", "-c", MICRO]),
            ({"side": "rust", "program": "call-costs", "variant": "binding"},
             [self.rpy, self.rust_dir / "python" / "call_costs.py"]),
        ]
        for r in range(1, rounds + 1):
            for meta, cmd in plan:
                self.must(self.run("series.jsonl", {"round": r, **meta}, cmd))

    def profile(self):
        prof = self.out / "profiles"
        prof.mkdir(exist_ok=True)
        rust_runs = {
            "rust-bench-games": [self.rust_bin / "bench-games", "--games", "400000", "--seed", "3"],
            "rust-bench-clone": [self.rust_bin / "bench-clone", "--games", "3000", "--seed", "3",
                                 "--every", "10", "--reps", "100"],
        }
        for name, cmd in rust_runs.items():
            p = subprocess.Popen([str(c) for c in cmd], stdout=subprocess.DEVNULL)
            time.sleep(0.5)
            subprocess.run(["sample", str(p.pid), "4", "-mayDie", "-file", str(prof / f"{name}.sample.txt")],
                           capture_output=True, check=True)
            p.wait()
        py_runs = {
            "python-bench-games": "from dominion_proto.cli import bench_games; "
                                  "bench_games(['--games', '1000', '--seed', '3'])",
            "python-bench-clone": "from dominion_proto.cli import bench_clone; "
                                  "bench_clone(['--games', '50', '--seed', '3', '--every', '10', '--reps', '100'])",
        }
        for name, stmt in py_runs.items():
            raw = prof / f"{name}.prof"
            subprocess.run([str(self.py / "python"), "-c",
                            f"import cProfile; cProfile.run({stmt!r}, {str(raw)!r})"],
                           capture_output=True, check=True)
            text = subprocess.run([str(self.py / "python"), "-c",
                                   f"import pstats; pstats.Stats({str(raw)!r}).sort_stats('tottime').print_stats(25)"],
                                  capture_output=True, text=True, check=True).stdout
            (prof / f"{name}.pstats.txt").write_text(text)
            raw.unlink()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("phase", choices=["env", "selfcheck", "sanity", "series", "profile"])
    ap.add_argument("--out", required=True)
    ap.add_argument("--rust-dir", required=True)
    ap.add_argument("--rust-bin", required=True)
    ap.add_argument("--rust-mimalloc-bin", required=True)
    ap.add_argument("--python-venv", required=True)
    ap.add_argument("--rust-venv", required=True)
    ap.add_argument("--rounds", type=int, default=7)
    args = ap.parse_args()
    h = Harness(args)
    if args.phase == "series":
        h.series(args.rounds)
    else:
        getattr(h, args.phase)()


if __name__ == "__main__":
    main()
