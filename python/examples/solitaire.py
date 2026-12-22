"""One learner beside an idle seat, played by a fixed buy rule: ``dominion.solitaire``.

The run prints, over complete games, the learner's own turn on which it gained its 4th and its
8th Province and on which the game ended on three empty piles, the games cut by the turn limit,
and the wall time.

    uv run --locked python examples/solitaire.py --games 2000 --rows 256 --seed 1
    uv run --locked python examples/solitaire.py --games 2000 --rows 256 --seed 1 --learner piles

``--kingdom`` names a set of ``dominion.solitaire.SETS``. ``--learner`` picks the buy rule:
``money`` (``dominion.policies.BigMoney``), ``witch`` or ``militia`` (BigMoney that also buys
that Attack when it cannot afford a Gold, and plays it), or ``piles`` (buys an Estate, else the
cheapest kingdom card it can, else a Curse, to end the game on three empty piles).
"""

from __future__ import annotations

import argparse
import time
from collections.abc import Callable

import numpy as np

import dominion as dm
from dominion.layout import FIELDS, PHASES
from dominion.policies import BigMoney, choice_of

# bench/learner_budget.py imports decline and own_turn_of from this file.
from dominion.solitaire import SETS, decline, own_turn_of, run

CHEAP_CARDS = ("Cellar", "Chapel", "Moat", "Harbinger", "Merchant", "Vassal", "Village", "Workshop")
"""The base set's kingdom cards that cost 2, then those that cost 3: with the Estates and the
Curses, the cheapest piles."""

_ASKER_KIND = FIELDS["asker_kind"].offset
_ASKER = FIELDS["asker"].offset


class Buys(BigMoney):
    """BigMoney's turn with another buy order; with ``play``, plays that card when it can."""

    def __init__(self, seed: int, buys: tuple[str, ...], play: str | None = None):
        self.BUYS = buys
        super().__init__(seed)
        self.play = choice_of(play) if play else None

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = super().__call__(obs, mask)
        if self.play:
            action = (obs[:, _ASKER_KIND] == 0) & (obs[:, _ASKER] == PHASES.index("action"))
            actions[action & mask[:, self.play]] = self.play
        return actions


def learner_of(name: str, kingdom: tuple[str, ...], seed: int) -> Callable[[np.ndarray, np.ndarray], np.ndarray]:
    if name == "money":
        return BigMoney(seed)
    if name in ("witch", "militia"):
        card = name.capitalize()
        if card not in kingdom:
            raise SystemExit(f"{card} is not in the kingdom")
        return Buys(seed, ("Province", "Gold", card, "Silver"), card)
    return Buys(seed, ("Estate", *(c for c in CHEAP_CARDS if c in kingdom), "Curse"))


def main() -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--games", type=int, default=2000)
    p.add_argument("--rows", type=int, default=256)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--turn-limit", type=int, default=dm.DEFAULT_TURN_LIMIT)
    p.add_argument("--kingdom", choices=tuple(SETS), default="First Game")
    p.add_argument("--learner", choices=("money", "witch", "militia", "piles"), default="money")
    args = p.parse_args()
    kingdom = SETS[args.kingdom]
    learner = learner_of(args.learner, kingdom, args.seed)
    env = dm.VecEnv(args.rows, args.seed, kingdom=kingdom, turn_limit=args.turn_limit)
    start = time.perf_counter()
    result = run(env, learner, args.games, province_points=args.learner != "piles")
    seconds = time.perf_counter() - start
    print(f"seed {args.seed}, {args.rows} games at a time, {args.kingdom}, learner {args.learner}, turn limit {args.turn_limit}")
    print(result.summary())
    print(f"seconds {seconds:.1f}, of which in the engine {env.timing()['engine_ns'] / 1e9:.1f}")


if __name__ == "__main__":
    main()
