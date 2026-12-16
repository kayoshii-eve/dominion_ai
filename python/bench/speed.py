"""Preliminary speed of the package from Python, one thread, on a shared machine.

VecEnv with a NumPy-only uniform policy at several batch sizes, timed by part: the policy, the
whole ``step`` call, and inside it the engine's own counters (engine, new games, writing rows).
The rest of the call is the crossing: argument checks, the Python wrapper, borrowing the arrays,
releasing the GIL. Then the single-game handle's calls. Prints the load average before and after.

    uv run --locked python bench/speed.py [--sizes 1,64,1024,8192] [--decisions 2000000]
"""

import argparse
import os
import time

import numpy as np

import dominion as dm
from dominion.policies import Uniform

KINGDOM = ["Village", "Smithy", "Militia", "Moat", "Market", "Cellar", "Chapel", "Library", "Witch", "Mine"]


def load() -> str:
    return " ".join(f"{x:.2f}" for x in os.getloadavg())


def batch(n: int, decisions: int, seed: int) -> str:
    env = dm.VecEnv(n, seed)
    out = env.reset()
    policy = Uniform(seed)
    calls = max(1, decisions // n)
    before = env.timing()
    policy_s = step_s = 0.0
    games = 0
    start = time.perf_counter()
    for _ in range(calls):
        t0 = time.perf_counter()
        actions = policy(out.obs, out.mask)
        t1 = time.perf_counter()
        env.step(actions, out=out)
        t2 = time.perf_counter()
        policy_s += t1 - t0
        step_s += t2 - t1
        games += int(out.done.sum())
    wall = time.perf_counter() - start
    after = env.timing()
    d = n * calls
    part = {k: (after[k] - before[k]) / d for k in ("engine_ns", "start_ns", "write_ns")}
    step_ns = step_s * 1e9 / d
    crossing = step_ns - sum(part.values())
    return (
        f"rows={n} calls={calls} decisions={d} games={games} seconds={wall:.2f} "
        f"decisions_per_second={d / wall:.0f} games_per_second={games / wall:.1f} | ns_per_decision "
        f"total={wall * 1e9 / d:.1f} policy={policy_s * 1e9 / d:.1f} step_call={step_ns:.1f} "
        f"engine={part['engine_ns']:.1f} new_games={part['start_ns']:.1f} write_rows={part['write_ns']:.1f} "
        f"crossing={crossing:.1f}"
    )


def per_call(f, count: int) -> float:
    start = time.perf_counter()
    for _ in range(count):
        f()
    return (time.perf_counter() - start) * 1e9 / count


def handle(count: int, seed: int) -> str:
    rng = np.random.default_rng(seed)
    recorded: list[tuple[int, list[int]]] = []
    total = 0
    while total < count:
        s = int(rng.integers(2**62))
        g, actions = dm.Game(KINGDOM, s), []
        while not g.over:
            a = int(rng.choice(np.flatnonzero(g.legal_mask())))
            actions.append(a)
            g.step(a)
        recorded.append((s, actions))
        total += len(actions)
    steps, step_s = 0, 0.0
    for s, actions in recorded:
        g = dm.Game(KINGDOM, s)
        step = g.step
        t = time.perf_counter()
        for a in actions:
            step(a)
        step_s += time.perf_counter() - t
        steps += len(actions)
    middle = dm.Game(KINGDOM, recorded[0][0])
    for a in recorded[0][1][:200]:
        middle.step(a)
    actor = middle.decision[0]
    n = count // 4
    clone = per_call(lambda: middle.clone(1), n)
    observe = per_call(lambda: middle.observe(actor), n)
    mask = per_call(middle.legal_mask, n)
    determinize = per_call(lambda: middle.determinize(actor, 1), n)
    over = per_call(lambda: middle.over, n)
    return (
        f"handle steps={steps} ns_per_step={step_s * 1e9 / steps:.1f} | calls={n} ns_per_clone={clone:.1f} "
        f"ns_per_observe={observe:.1f} ns_per_legal_mask={mask:.1f} ns_per_determinize={determinize:.1f} "
        f"ns_per_trivial_getter={over:.1f}"
    )


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--sizes", default="1,64,1024,8192")
    p.add_argument("--decisions", type=int, default=2_000_000)
    p.add_argument("--handle", type=int, default=400_000)
    p.add_argument("--seed", type=int, default=1)
    args = p.parse_args()
    print(f"preliminary, one thread; load before {load()}")
    for n in (int(x) for x in args.sizes.split(",")):
        print(batch(n, args.decisions if n > 1 else args.decisions // 10, args.seed), flush=True)
    print(handle(args.handle, args.seed), flush=True)
    print(f"load after {load()}")


if __name__ == "__main__":
    main()
