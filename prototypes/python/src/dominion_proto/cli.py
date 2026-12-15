import argparse
import copy
import json
import pickle
import random
import statistics
import sys
import time

from . import engine
from .engine import COPPER, ESTATE, NP, PILE, Game


def game_seed(seed, i):
    return (seed * 1_000_003 + i) & engine.M64


def parse(argv, *extra):
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", type=int, required=True)
    ap.add_argument("--seed", type=int, required=True)
    for name, typ, default in extra:
        ap.add_argument(name, type=typ, default=default)
    return ap.parse_args(argv)


def expected_totals():
    t = PILE[:]
    t[COPPER] += 7 * NP
    t[ESTATE] += 3 * NP
    return t


def consistent(g, totals):
    if g.card_totals() != totals or min(g.supply) < 0:
        return False
    if g.done:
        return True
    return bool(g.legal) and 0 <= g.decider < NP


def play_checked(g, agent, totals, treasure_first, record=None):
    rnd = agent.random
    ok = consistent(g, totals)
    while not g.done:
        legal = g.legal
        if treasure_first and g.kind == engine.K_BUY:
            legal = [a for a in legal if 0 <= a < engine.BUY] or legal
        a = legal[int(rnd() * len(legal))]
        if record is not None:
            record.append(a)
        g.step(a)
        ok = consistent(g, totals) and ok
    return ok


def plain_data(snapshot):
    try:
        json.dumps(snapshot)
    except TypeError:
        return False
    return True


def replay(g, actions):
    try:
        for a in actions:
            g.step(a)
    except ValueError:
        return False
    return True


def selfcheck(argv=None):
    args = parse(sys.argv[1:] if argv is None else argv)
    totals = expected_totals()
    inv = rep = clo = 0
    for i in range(args.games):
        gs = game_seed(args.seed, i)
        agent = random.Random(gs)
        treasure_first = i % 2 == 1
        g = Game(gs)
        actions = []
        inv_ok = play_checked(g, agent, totals, treasure_first, actions)
        final = g.snapshot()

        k = agent.randrange(len(actions))
        r = Game(gs)
        replay_ok = replay(r, actions[:k])
        before = r.snapshot()
        inv_ok = plain_data(before) and inv_ok
        c1 = r.clone()
        clone_ok = c1.snapshot() == before
        clone_ok = replay(c1, actions[k:]) and c1.snapshot() == final and clone_ok
        clone_ok = r.snapshot() == before and clone_ok
        c2 = r.clone()
        inv_ok = play_checked(c2, random.Random(gs + 1), totals, treasure_first) and inv_ok
        clone_ok = r.snapshot() == before and clone_ok
        c1_end, c2_end = c1.snapshot(), c2.snapshot()
        replay_ok = replay(r, actions[k:]) and r.snapshot() == final and replay_ok
        clone_ok = c1.snapshot() == c1_end and c2.snapshot() == c2_end and clone_ok

        inv += not inv_ok
        rep += not replay_ok
        clo += not clone_ok
    out = {
        "games": args.games,
        "invariant_failures": inv,
        "replay_mismatches": rep,
        "clone_mismatches": clo,
    }
    print(json.dumps(out))
    sys.exit(1 if inv or rep or clo else 0)


def bench_games(argv=None):
    args = parse(sys.argv[1:] if argv is None else argv)
    decisions = turns = capped = ties = checksum = 0
    wins = [0] * NP
    t0 = time.perf_counter()
    for i in range(args.games):
        gs = game_seed(args.seed, i)
        rnd = random.Random(gs).random
        g = Game(gs)
        step = g.step
        while not g.done:
            legal = g.legal
            step(legal[int(rnd() * len(legal))])
            decisions += 1
        turns += g.total_turns
        capped += g.capped
        w = g.winner()
        if w < 0:
            ties += 1
        else:
            wins[w] += 1
        for s in g.scores():
            checksum = (checksum * 1_000_003 + s + 1000) & engine.M64
    seconds = time.perf_counter() - t0
    print(json.dumps({
        "games": args.games,
        "seconds": seconds,
        "games_per_sec": args.games / seconds,
        "decisions": decisions,
        "decisions_per_sec": decisions / seconds,
        "mean_normal_turns_per_game": turns / args.games,
        "mean_decisions_per_game": decisions / args.games,
        "capped_games": capped,
        "wins_p0": wins[0],
        "wins_p1": wins[1],
        "ties": ties,
        "final_state_checksum": checksum,
    }))


CLONERS = {
    "manual": Game.clone,
    "deepcopy": copy.deepcopy,
    "pickle": lambda g: pickle.loads(pickle.dumps(g, pickle.HIGHEST_PROTOCOL)),
}


def bench_clone(argv=None):
    args = parse(
        sys.argv[1:] if argv is None else argv,
        ("--every", int, 10),
        ("--reps", int, 100),
        ("--method", str, "manual"),
    )
    clone = CLONERS[args.method]
    reps = range(args.reps)
    samples = []
    checksum = n = 0
    for i in range(args.games):
        gs = game_seed(args.seed, i)
        rnd = random.Random(gs).random
        g = Game(gs)
        while not g.done:
            if n % args.every == 0:
                t0 = time.perf_counter_ns()
                clones = [clone(g) for _ in reps]
                t1 = time.perf_counter_ns()
                samples.append((t1 - t0) / args.reps)
                for c in clones:
                    checksum = (checksum + c.rng + len(c.stack) + c.supply[0]) & engine.M64
            n += 1
            legal = g.legal
            g.step(legal[int(rnd() * len(legal))])
    samples.sort()
    print(json.dumps({
        "method": args.method,
        "samples": len(samples),
        "clone_ns_median": statistics.median(samples),
        "clone_ns_mean": statistics.fmean(samples),
        "clone_ns_p95": samples[int(0.95 * (len(samples) - 1))],
        "reps": args.reps,
        "clone_checksum": checksum,
    }))
