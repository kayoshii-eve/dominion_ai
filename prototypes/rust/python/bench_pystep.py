import argparse
import json
import random
import time

import dominion_proto as dp


def run(games, seed):
    randrange = random.Random(seed).randrange
    Game, game_seed = dp.Game, dp.game_seed
    decisions = 0
    checksum = 0
    t0 = time.perf_counter()
    for i in range(games):
        g = Game(game_seed(seed, i))
        legal = g.legal_actions()
        while legal:
            legal = g.step(legal[randrange(len(legal))])
            decisions += 1
        _, _, vp0, vp1 = g.result()
        checksum += vp0 * 1000 + vp1
    return time.perf_counter() - t0, decisions, checksum


def record(games, seed):
    randrange = random.Random(seed).randrange
    seeds, lengths, actions = [], [], []
    for i in range(games):
        s = dp.game_seed(seed, i)
        g = dp.Game(s)
        legal = g.legal_actions()
        n = 0
        while legal:
            a = legal[randrange(len(legal))]
            actions.append(a)
            legal = g.step(a)
            n += 1
        seeds.append(s)
        lengths.append(n)
    return seeds, lengths, actions


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", type=int, required=True)
    ap.add_argument("--seed", type=int, required=True)
    ap.add_argument("--native-baseline", action="store_true")
    args = ap.parse_args()
    seconds, decisions, checksum = run(args.games, args.seed)
    out = {
        "games": args.games,
        "seconds": round(seconds, 4),
        "games_per_sec": round(args.games / seconds, 1),
        "decisions": decisions,
        "ns_per_step": round(seconds * 1e9 / decisions, 1),
        "mean_decisions_per_game": round(decisions / args.games, 2),
    }
    if args.native_baseline:
        seeds, lengths, actions = record(args.games, args.seed)
        native_seconds, native_checksum = dp.native_replay(seeds, lengths, actions)
        native_ns = native_seconds * 1e9 / decisions
        out["native_seconds"] = round(native_seconds, 4)
        out["native_ns_per_step"] = round(native_ns, 1)
        out["overhead_ns_per_step"] = round(out["ns_per_step"] - native_ns, 1)
        out["same_games"] = native_checksum == checksum and sum(lengths) == decisions
    print(json.dumps(out))


if __name__ == "__main__":
    main()
