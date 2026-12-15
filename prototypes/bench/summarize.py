"""Reduces series.jsonl to median and range per quantity, and derives the playout numbers.

Writes summary.json and summary.md next to the input.
"""

import json
import re
import statistics
import sys
from pathlib import Path

QUANTITIES = [
    ("rust", "bench-games", "default", "decisions_per_sec"),
    ("python", "bench-games", "default", "decisions_per_sec"),
    ("rust", "bench-games", "mimalloc", "decisions_per_sec"),
    ("rust", "bench-games", "default", "games_per_sec"),
    ("python", "bench-games", "default", "games_per_sec"),
    ("rust", "bench-games", "mimalloc", "games_per_sec"),
    ("rust", "bench-clone", "default", "clone_ns_median"),
    ("python", "bench-clone", "gc-on", "clone_ns_median"),
    ("rust", "bench-clone", "mimalloc", "clone_ns_median"),
    ("python", "bench-clone", "gc-off", "clone_ns_median"),
    ("rust", "bench-clone", "default", "clone_ns_p95"),
    ("python", "bench-clone", "gc-on", "clone_ns_p95"),
    ("rust", "bench-clone", "mimalloc", "clone_ns_p95"),
    ("python", "bench-clone", "gc-off", "clone_ns_p95"),
    ("rust", "bench-pystep", "binding", "ns_per_step"),
    ("rust", "bench-pystep", "binding", "native_ns_per_step"),
    ("rust", "bench-pystep", "binding", "overhead_ns_per_step"),
    ("python", "bench-pystep", "default", "ns_per_step"),
    ("python", "micro", "default", "choose_randrange_ns"),
    ("python", "micro", "default", "choose_random_ns"),
    ("python", "micro", "default", "legal_check_in_tuple_ns"),
    ("rust", "call-costs", "binding", "clone"),
    ("rust", "call-costs", "binding", "legal_actions"),
    ("rust", "call-costs", "binding", "randrange"),
]

PAIRS = [
    ("decisions per second, native loop",
     ("rust", "bench-games", "default", "decisions_per_sec"),
     ("python", "bench-games", "default", "decisions_per_sec")),
    ("clone median ns, Rust default against Python GC on",
     ("rust", "bench-clone", "default", "clone_ns_median"),
     ("python", "bench-clone", "gc-on", "clone_ns_median")),
    ("clone median ns, Rust default against Python GC off",
     ("rust", "bench-clone", "default", "clone_ns_median"),
     ("python", "bench-clone", "gc-off", "clone_ns_median")),
    ("ns per step driven from Python, Rust binding against pure Python",
     ("rust", "bench-pystep", "binding", "ns_per_step"),
     ("python", "bench-pystep", "default", "ns_per_step")),
    ("clone median ns, Rust mimalloc against Rust default",
     ("rust", "bench-clone", "mimalloc", "clone_ns_median"),
     ("rust", "bench-clone", "default", "clone_ns_median")),
]


COPY = ("_platform_memmove", "DYLD-STUB$$memcpy", "__bzero", "_platform_memset")


def sample_shares(path):
    """Top-of-stack shares from macOS `sample`. mach_absolute_time is counted as allocator
    time because the call graph shows macOS's _xzm_free calling it."""
    text = path.read_text().split("Sort by top of stack, same collapsed (when >= 5):\n")[1]
    groups = {}
    total = 0
    for ln in text.splitlines():
        m = re.match(r"\s+(.+?)\s+\(in (.+?)\)\s+(\d+)$", ln)
        if not m:
            break
        sym, lib, n = m.group(1), m.group(2), int(m.group(3))
        sym = re.sub(r"::h[0-9a-f]{16}$", "", sym)
        if lib == "libsystem_malloc.dylib" or "mach_absolute_time" in sym or sym in (
                "DYLD-STUB$$malloc", "DYLD-STUB$$free"):
            key = "allocator (libsystem_malloc, incl. mach_absolute_time called from _xzm_free)"
        elif sym in COPY:
            key = "memory copy and zeroing"
        else:
            key = sym
        groups[key] = groups.get(key, 0) + n
        total += n
    return {"samples_listed": total,
            "shares": {k: round(v / total, 3) for k, v in sorted(groups.items(), key=lambda kv: -kv[1])}}


def pstats_shares(path):
    text = path.read_text()
    total = float(re.search(r"in ([\d.]+) seconds", text).group(1))
    rows = []
    for ln in text.splitlines():
        m = re.match(r"\s*[\d/]+\s+([\d.]+)\s+[\d.]+\s+[\d.]+\s+[\d.]+\s+(.+)$", ln)
        if m:
            name = re.sub(r"^.*/src/dominion_proto/", "", m.group(2))
            rows.append((name, round(float(m.group(1)) / total, 3)))
    return {"profiled_seconds": total, "tottime_shares_top8": rows[:8]}


def same_work(out):
    recs = [json.loads(ln) for ln in (out / "sanity.jsonl").read_text().splitlines() if ln.strip()]
    rows = {}
    for r in recs:
        res = r["result"]
        if r["program"] == "bench-games":
            g = res["games"]
            rows[f"{r['side']}/bench-games/seed{r['seed']}"] = {
                "games": g,
                "mean_normal_turns_per_game": res["mean_normal_turns_per_game"],
                "mean_decisions_per_game": res["mean_decisions_per_game"],
                "wins_p0_share": res["wins_p0"] / g,
                "wins_p1_share": res["wins_p1"] / g,
                "ties_share": res["ties"] / g,
                "capped_games": res["capped_games"],
                "final_state_checksum": res["final_state_checksum"],
            }
        elif r["program"] == "bench-clone":
            rows[f"{r['side']}/bench-clone/seed{r['seed']}"] = {"clone_checksum": res["clone_checksum"]}
        else:
            rows[f"{r['side']}/{r['program']}"] = res
    for key in ("mean_normal_turns_per_game", "mean_decisions_per_game"):
        a = rows["rust/bench-games/seed1"][key]
        b = rows["python/bench-games/seed1"][key]
        rows[f"seed1 relative difference in {key}"] = abs(a - b) / a
    return rows


def load1(up):
    m = re.search(r"load averages?: ([\d.]+)", up)
    return float(m.group(1)) if m else None


def stats(values):
    return {
        "runs": len(values),
        "median": statistics.median(values),
        "min": min(values),
        "max": max(values),
    }


def main():
    out = Path(sys.argv[1])
    recs = [json.loads(ln) for ln in (out / "series.jsonl").read_text().splitlines() if ln.strip()]
    by = {}
    for r in recs:
        for (side, prog, var, key) in QUANTITIES:
            if (r["side"], r["program"], r["variant"]) == (side, prog, var):
                by.setdefault((side, prog, var, key), []).append(float(r["result"][key]))
    q = {"/".join(k): stats(v) for k, v in by.items()}

    def med(side, prog, var, key):
        return q["/".join((side, prog, var, key))]["median"]

    pairs = []
    for name, a, b in PAIRS:
        sa, sb = q["/".join(a)], q["/".join(b)]
        overlap = sa["min"] <= sb["max"] and sb["min"] <= sa["max"]
        pairs.append({
            "pair": name,
            "a": "/".join(a), "b": "/".join(b),
            "factor_in_favour_of_a": sa["median"] / sb["median"] if a[3].endswith("per_sec")
            else sb["median"] / sa["median"],
            "ranges_overlap": overlap,
        })

    games = [r for r in recs if r["program"] == "bench-games" and r["variant"] == "default"]
    dpg = {s: statistics.median(r["result"]["mean_decisions_per_game"] for r in games if r["side"] == s)
           for s in ("rust", "python")}
    derived = {}
    for side, clone_var in (("rust", "default"), ("python", "gc-on"), ("python", "gc-off")):
        ns_dec = 1e9 / med(side, "bench-games", "default", "decisions_per_sec")
        clone = med(side, "bench-clone", clone_var, "clone_ns_median")
        remaining = dpg[side] / 2
        cost = clone + remaining * ns_dec
        derived[f"{side}/{clone_var}"] = {
            "ns_per_decision": ns_dec,
            "clone_ns": clone,
            "mean_remaining_decisions": remaining,
            "midgame_playout_ns": cost,
            "midgame_playouts_per_sec": 1e9 / cost,
            "full_game_playouts_per_sec": med(side, "bench-games", "default", "games_per_sec"),
        }
    step = med("rust", "bench-pystep", "binding", "ns_per_step")
    native = med("rust", "bench-pystep", "binding", "native_ns_per_step")
    chooser = med("python", "micro", "default", "choose_randrange_ns")
    derived["pystep"] = {
        "python_driven_ns_per_step": step,
        "native_ns_per_step": native,
        "chooser_ns": chooser,
        "share_outside_native_step": (step - native) / step,
        "crossing_ns_excluding_chooser": step - native - chooser,
        "share_crossing_excluding_chooser": (step - native - chooser) / step,
    }

    loads = [load1(r["uptime_before"]) for r in recs]
    cpu_ratio = {}
    for r in recs:
        if r["program"] in ("bench-games", "bench-clone") and r["wall_s"] > 0:
            cpu_ratio.setdefault(f"{r['side']}/{r['program']}/{r['variant']}", []).append(
                r["child_cpu_s"] / r["wall_s"])
    summary = {
        "records": len(recs),
        "rounds": max(r["round"] for r in recs),
        "ncpu": sorted({r["ncpu"] for r in recs}),
        "load1": {"min": min(loads), "max": max(loads), "median": statistics.median(loads)},
        "first_started": recs[0]["started"],
        "last_started": recs[-1]["started"],
        "quantities": q,
        "pairs": pairs,
        "derived": derived,
        "child_cpu_over_wall": {k: stats(v) for k, v in cpu_ratio.items()},
        "same_work": same_work(out),
        "profiles": {
            p.name: sample_shares(p) if p.suffix == ".txt" and "sample" in p.name else pstats_shares(p)
            for p in sorted((out / "profiles").glob("*.txt"))
        },
    }
    (out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")

    lines = ["| quantity | runs | median | min | max |", "|---|---:|---:|---:|---:|"]
    for k, s in q.items():
        lines.append(f"| {k} | {s['runs']} | {s['median']:.1f} | {s['min']:.1f} | {s['max']:.1f} |")
    lines += ["", "| pair (a against b) | factor in favour of a, from medians | ranges overlap |", "|---|---:|---|"]
    for p in pairs:
        lines.append(f"| {p['pair']} | {p['factor_in_favour_of_a']:.2f} | {p['ranges_overlap']} |")
    (out / "summary.md").write_text("\n".join(lines) + "\n")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
