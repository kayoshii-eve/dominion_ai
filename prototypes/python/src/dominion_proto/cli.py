import argparse
import json
import random
import sys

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


def play_checked(g, agent, totals, record=None):
    rnd = agent.random
    ok = consistent(g, totals)
    while not g.done:
        legal = g.legal
        a = legal[int(rnd() * len(legal))]
        if record is not None:
            record.append(a)
        g.step(a)
        ok = consistent(g, totals) and ok
    return ok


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
        g = Game(gs)
        actions = []
        inv_ok = play_checked(g, agent, totals, actions)
        final = g.snapshot()

        k = agent.randrange(len(actions))
        r = Game(gs)
        replay_ok = replay(r, actions[:k])
        before = r.snapshot()
        c1 = r.clone()
        clone_ok = c1.snapshot() == before
        clone_ok = replay(c1, actions[k:]) and c1.snapshot() == final and clone_ok
        clone_ok = r.snapshot() == before and clone_ok
        c2 = r.clone()
        inv_ok = play_checked(c2, random.Random(gs + 1), totals) and inv_ok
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
