"""Uniform against BigMoney over complete games, seats alternating, with the result table.

    uv run --locked python examples/match.py --games 10000 --rows 512 --seed 1
"""

import argparse
import time

import dominion as dm
from dominion.policies import BigMoney, Uniform


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--games", type=int, default=10_000)
    p.add_argument("--rows", type=int, default=512)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--turn-limit", type=int, default=dm.DEFAULT_TURN_LIMIT)
    args = p.parse_args()
    env = dm.VecEnv(args.rows, args.seed, turn_limit=args.turn_limit)
    start = time.perf_counter()
    tally = dm.play(env, Uniform(args.seed), BigMoney(args.seed + 1), args.games)
    seconds = time.perf_counter() - start
    print(
        f"seed {args.seed}, {args.rows} games at a time, random kingdoms of {len(dm.kingdom_cards())} cards,"
        f" turn limit {args.turn_limit}"
    )
    print(tally.table(("Uniform", "BigMoney")))
    print(f"seconds {seconds:.1f}")


if __name__ == "__main__":
    main()
