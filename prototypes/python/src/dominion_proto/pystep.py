import argparse
import json
import random
import time

from dominion_proto import Game


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", type=int, required=True)
    ap.add_argument("--seed", type=int, required=True)
    args = ap.parse_args()
    rng = random.Random(args.seed)
    decisions = 0
    t0 = time.perf_counter()
    for i in range(args.games):
        g = Game((args.seed * 1_000_003 + i) & ((1 << 64) - 1))
        while not g.done:
            legal = g.legal
            g.step(legal[rng.randrange(len(legal))])
            decisions += 1
    seconds = time.perf_counter() - t0
    print(json.dumps({
        "games": args.games,
        "seconds": seconds,
        "games_per_sec": args.games / seconds,
        "decisions": decisions,
        "ns_per_step": seconds * 1e9 / decisions,
        "mean_decisions_per_game": decisions / args.games,
    }))
