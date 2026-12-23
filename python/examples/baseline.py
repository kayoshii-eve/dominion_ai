"""The baseline table: every pair of fixed buy-rule bots and Uniform, both seat orders.

    uv run --locked python examples/baseline.py --games 2000 --rows 256 --seed 1

Each pair plays ``--games`` games on each fixed kingdom; the games alternate who goes first, so
each bot goes first in half of them. Pair ``k`` of the kingdom list uses env seed ``seed + k``
(bot seeds are env seed + 1000 and + 2000), so a run is reproducible. A game cut by the turn limit
was not ended by the rules: it is counted in its own column and left out of every rate and of the mean turns.
Turns are turn numbers of the engine (each player's turn counts one), so a game of 20 turns each
is 40 turns.
"""

import argparse
import itertools
import math
import time

import numpy as np

import dominion as dm
from dominion import layout
from dominion.bots import BigMilitia, BigMoneyGreening, BigMoneyRule, BigSmithy
from dominion.policies import Uniform

BOTS = {
    "Uniform": Uniform,
    "BigMoney": BigMoneyRule,
    "BigMoneyGreening": BigMoneyGreening,
    "BigSmithy": BigSmithy,
    "BigMilitia": BigMilitia,
}

KINGDOMS = {
    "K1": ["Smithy", "Militia", "Village", "Market", "Cellar", "Moat", "Chapel", "Witch", "Library", "Moneylender"],
    "K2": ["Smithy", "Militia", "Mine", "Remodel", "Workshop", "Festival", "Laboratory", "Council Room", "Gardens", "Bandit"],
}


def play_pair(env: dm.VecEnv, a, b, games: int):
    """The tally of ``games`` complete games and the final turn number of each scored game."""
    tally, turns = dm.Tally(), []
    batch = env.reset()
    highest = np.zeros(env.n, np.int64)
    while tally.games < games:
        highest = np.maximum(highest, layout.get(batch.obs, "turn_number"))
        batch = env.step(dm.act(batch, a, b), out=batch)
        for i in np.flatnonzero(batch.done):
            if tally.games < games:
                limited = bool(batch.ended_limit[i])
                tally.add(batch.score[i], batch.outcome[i], int(batch.ended_seat_a[i]), limited=limited)
                if not limited:
                    turns.append(int(highest[i]))
            highest[i] = 0
    return tally, turns


def row(name_a: str, name_b: str, tally: dm.Tally, turns: list[int]) -> str:
    wa, wb, ties, scored = tally.wins[0], tally.wins[1], tally.ties, tally.scored
    decisive = wa + wb
    z = (wa - wb) / math.sqrt(decisive) if decisive else 0.0
    verdict = "outside" if abs(z) > 1.96 else "inside"
    rate = lambda k: f"{k / scored:.3f} ({k})" if scored else "-"
    mean = f"{sum(turns) / len(turns):.1f}" if turns else "-"
    return (
        f"| {name_a} | {name_b} | {rate(wa)} | {rate(wb)} | {rate(ties)} | {tally.limited} | {mean} "
        f"| {z:+.2f} | {verdict} |"
    )


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--games", type=int, default=2000, help="games a pair on each kingdom")
    p.add_argument("--rows", type=int, default=256)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--turn-limit", type=int, default=dm.DEFAULT_TURN_LIMIT)
    args = p.parse_args()
    start = time.perf_counter()
    for kname, kingdom in KINGDOMS.items():
        print(f"\n### {kname}: {', '.join(kingdom)}\n")
        print("| A | B | A wins | B wins | ties | cut by limit | mean turns | z | difference vs 50:50 |")
        print("|---|---|---|---|---|---|---|---|---|")
        first = [0, 0]
        for k, (na, nb) in enumerate(itertools.combinations(BOTS, 2)):
            seed = args.seed + k
            env = dm.VecEnv(args.rows, seed, kingdom=kingdom, turn_limit=args.turn_limit)
            tally, turns = play_pair(env, BOTS[na](seed + 1000), BOTS[nb](seed + 2000), args.games)
            first[0] += tally.wins_first[0] + tally.wins_first[1]
            first[1] += tally.scored
            print(row(na, nb, tally, turns), flush=True)
        print(f"\nGoing first wins {first[0] / first[1]:.3f} of {first[1]} scored games on {kname}.")
    print(f"\nseed {args.seed}, {args.games} games a pair a kingdom, {args.rows} games at a time, turn limit {args.turn_limit}")
    print(f"seconds {time.perf_counter() - start:.1f}")


if __name__ == "__main__":
    main()
