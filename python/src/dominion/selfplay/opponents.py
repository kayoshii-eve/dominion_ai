"""Bots of known strategies that a net is measured against (docs/design/selfplay-base.md, section 6):
double Witch, a Chapel deck, Village + Smithy. For evaluation only: no net trains against them or
copies them. NumPy only.

A bot follows its own rules only in a game whose kingdom holds every card of ``CARDS``; in any
other game it answers as ``BigMoneyGreening`` of the same seed. It buys and plays its own cards
and no other kingdom card. A decision inside another player's card (a discard to Militia, a
reaction) is a uniform draw, as BigMoneyGreening's is.

    uv run --locked python -m dominion.selfplay.opponents --games 4000 --seed 1
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass

import numpy as np

from dominion import layout
from dominion._core import STOP, card_number
from dominion.agents import act
from dominion.batch import VecEnv
from dominion.bots import GREENING, BigMoneyGreening, OwnAtMost, OwnTotalAtLeast, Rule, RuleBot, View, pick

_ASKER_KIND = layout.FIELDS["asker_kind"].offset
_ASKER = layout.FIELDS["asker"].offset


@dataclass(frozen=True)
class PileAtLeast:
    """The pile of ``card`` still holds ``n`` cards or more."""

    card: str
    n: int

    def holds(self, view: View) -> np.ndarray:
        return view.pile(self.card) >= self.n


@dataclass(frozen=True)
class TreasureAtLeast:
    """The viewer's Silvers and Golds are worth ``n`` coins or more."""

    n: int

    def holds(self, view: View) -> np.ndarray:
        return 2 * view.own_count("Silver") + 3 * view.own_count("Gold") >= self.n


class Opponent(RuleBot):
    """A ``RuleBot`` of the cards ``CARDS``, BigMoneyGreening where the kingdom lacks one."""

    CARDS: tuple[str, ...]

    def __init__(self, seed: int):
        super().__init__(seed)
        self.fallback = BigMoneyGreening(seed)

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        cards = layout.get(obs, "card")
        has = np.all([(cards == card_number(c)).any(axis=1) for c in self.CARDS], axis=0)
        return np.where(has, self.own_answer(obs, mask), self.fallback(obs, mask))

    def own_answer(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        """The answers in a game that holds the bot's cards."""
        return super().__call__(obs, mask)


class DoubleWitch(Opponent):
    """Greening Big Money with up to two Witches: the first bought before a Gold, the second after."""

    CARDS = PLAYS = ("Witch",)
    RULES = (
        *GREENING[:3],
        Rule("Witch", OwnAtMost("Witch", 0)),
        GREENING[3],
        Rule("Witch", OwnAtMost("Witch", 1)),
        GREENING[4],
    )


class ChapelMoney(Opponent):
    """One Chapel, bought before a Silver, over greening Big Money. It trashes Curses, Estates while
    5 or more Provinces are left, and Coppers once it owns a Silver or a Gold."""

    CARDS = PLAYS = ("Chapel",)
    RULES = (*GREENING[:4], Rule("Chapel", OwnAtMost("Chapel", 0)), GREENING[4])
    TRASH = (Rule("Curse"), Rule("Estate", PileAtLeast("Province", 5)), Rule("Copper", TreasureAtLeast(2)))

    def own_answer(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = super().own_answer(obs, mask)
        rows = np.flatnonzero((obs[:, _ASKER_KIND] == 1) & (obs[:, _ASKER] == card_number("Chapel")))
        if len(rows):
            trash = pick(self.TRASH, obs[rows], mask[rows])
            actions[rows] = np.where(trash >= 0, trash, STOP)
        return actions


class VillageSmithy(Opponent):
    """Greening Big Money with a Smithy, then a Village, then a second Smithy once the deck holds 14
    cards; Villages are played first."""

    CARDS = PLAYS = ("Village", "Smithy")
    RULES = (
        *GREENING[:4],
        Rule("Smithy", OwnAtMost("Smithy", 0)),
        Rule("Village", OwnAtMost("Village", 0)),
        Rule("Smithy", OwnAtMost("Smithy", 1), OwnTotalAtLeast(14)),
        GREENING[4],
    )


OPPONENTS = (DoubleWitch, ChapelMoney, VillageSmithy)


@dataclass(frozen=True)
class Result:
    """``share`` is wins plus half the ties over ``games`` games, ``low`` and ``high`` its 95%
    interval, ``turns`` the mean turn number at the end (both players' turns counted)."""

    games: int
    share: float
    low: float
    high: float
    turns: float
    limited: int


def against_greening(bot: RuleBot, kingdom: tuple[str, ...], games: int, seed: int, rows: int = 512) -> Result:
    """``bot`` against BigMoneyGreening over the games numbered 0 to ``games - 1`` of ``seed``,
    seats alternating by game number. A game ended at the turn limit has no result and is left
    out of ``share`` and ``turns``."""
    env = VecEnv(rows, seed, kingdom=list(kingdom))
    other = BigMoneyGreening(seed + 1)
    batch = env.reset()
    points = np.full(games, np.nan)
    turns = np.full(games, np.nan)
    left = games
    while left:
        number = layout.get(batch.obs, "turn_number").astype(np.int64)
        batch = env.step(act(batch, bot, other), out=batch)
        for i in np.flatnonzero(batch.done & (batch.ended_game < games)):
            left -= 1
            if not batch.ended_limit[i]:
                g = batch.ended_game[i]
                points[g] = (1 + batch.outcome[i, batch.ended_seat_a[i]]) / 2
                turns[g] = number[i]
    scored = points[~np.isnan(points)]
    share = float(scored.mean())
    half = 1.96 * float(scored.std(ddof=1)) / len(scored) ** 0.5
    return Result(games, share, share - half, share + half, float(np.nanmean(turns)), games - len(scored))


def main() -> None:
    p = argparse.ArgumentParser(description="Each bot against BigMoneyGreening.")
    p.add_argument("--games", type=int, default=4000)
    p.add_argument("--seed", type=int, default=1)
    args = p.parse_args()
    # Neither side buys any other kingdom card, so one kingdom with every bot's cards stands for all.
    kingdom = ("Chapel", "Smithy", "Village", "Witch", "Cellar", "Moat", "Market", "Library", "Mine", "Remodel")
    print("| bot | games | win share | 95% interval | mean turns | no result |")
    print("|---|---|---|---|---|---|")
    for bot in OPPONENTS:
        r = against_greening(bot(args.seed), kingdom, args.games, args.seed)
        print(f"| {bot.__name__} | {r.games} | {r.share:.3f} | {r.low:.3f} to {r.high:.3f} | {r.turns:.1f} | {r.limited} |")


if __name__ == "__main__":
    main()
