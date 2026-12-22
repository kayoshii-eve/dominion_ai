"""Fixed buy-rule bots: a declarative buy rule over what a row and its mask carry.

A buy rule is an ordered tuple of ``Rule(card, *conditions)``, read top down at a Buy decision of
the turn's player: the first rule whose card is offered by the mask (so affordable, in its pile
and legal) and whose conditions all hold is bought; if none is, the bot stops buying. A condition
reads only what a policy can see: the own deck by card, a pile, the own deck's size (see ``View``).
The row carries the coins of the turn and the buys left (``turn_coins``, ``turn_buys``), but no
rule reads them: "affordable" is the mask's.

Every other decision follows ``RuleBot``: the Action phase plays the cards of ``plays`` in that
order and then stops; the Treasure phase plays every Treasure at once; any other decision (a
discard to an Attack, a reaction, a choice inside a card) is answered uniformly at random among
the legal entries, from the bot's own seeded generator. A bot is deterministic given its seed.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from dominion import layout
from dominion._core import STOP, card_number
from dominion.policies import PLAY_ALL, Uniform, choice_of

_ASKER_KIND = layout.FIELDS["asker_kind"].offset
_ASKER = layout.FIELDS["asker"].offset
_STEP = layout.FIELDS["step"].offset
_ACTION, _TREASURE, _BUY = (layout.PHASES.index(p) for p in ("action", "treasure", "buy"))

# The viewer's own zones: hand, deck, discard, in play, tavern, aside. Zone ``z0`` is seat 0's and
# ``z1`` seat 1's, next to each other in ``ZONES``.
_OWN = [layout.ZONES.index(f"{z}0") for z in ("hand", "deck", "discard", "in_play", "tavern", "aside")]
assert all(layout.ZONES[i + 1] == layout.ZONES[i][:-1] + "1" for i in _OWN)
_SUPPLY = layout.ZONES.index("supply")


class View:
    """What a buy rule can read from a batch of rows, all of it from ``obs``: own cards by card
    (``known`` of the viewer's own zones, which holds the whole own deck wherever its cards lie)
    and a pile's size (``known`` of the Supply). A card the game does not have counts 0."""

    def __init__(self, obs: np.ndarray):
        n = len(obs)
        self.cards = layout.get(obs, "card")
        known = layout.get(obs, "known")
        zones = np.asarray(_OWN)[None, :] + layout.get(obs, "viewer").astype(np.intp)[:, None]
        self.own = known[np.arange(n)[:, None], zones].sum(axis=1, dtype=np.int64)
        self.supply = known[:, _SUPPLY].astype(np.int64)

    def own_count(self, card: str) -> np.ndarray:
        """Copies of ``card`` in the viewer's deck, per row."""
        return (self.own * (self.cards == card_number(card))).sum(axis=1)

    def own_total(self) -> np.ndarray:
        """Cards in the viewer's deck, per row."""
        return self.own.sum(axis=1)

    def pile(self, card: str) -> np.ndarray:
        """Copies of ``card`` left in the Supply, per row (0 when the game has no such pile)."""
        return (self.supply * (self.cards == card_number(card))).sum(axis=1)


@dataclass(frozen=True)
class PileAtMost:
    """The pile of ``card`` holds at most ``n`` cards (for example Provinces left)."""

    card: str
    n: int

    def holds(self, view: View) -> np.ndarray:
        return view.pile(self.card) <= self.n


@dataclass(frozen=True)
class OwnAtMost:
    """The viewer owns at most ``n`` copies of ``card``."""

    card: str
    n: int

    def holds(self, view: View) -> np.ndarray:
        return view.own_count(self.card) <= self.n


@dataclass(frozen=True)
class OwnTotalAtLeast:
    """The viewer's deck holds at least ``n`` cards."""

    n: int

    def holds(self, view: View) -> np.ndarray:
        return view.own_total() >= self.n


@dataclass(frozen=True)
class Rule:
    """Buy ``card`` when the mask offers it and every condition holds."""

    card: str
    when: tuple = ()

    def __init__(self, card: str, *when):
        object.__setattr__(self, "card", card)
        object.__setattr__(self, "when", tuple(when))


def pick(rules: tuple[Rule, ...], obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
    """For each row, the action index of the first rule that fires, or -1 when none does. Rows are
    the Buy decisions of the turn's player; the caller decides what -1 means."""
    view = View(obs)
    chosen = np.full(len(obs), -1, np.int64)
    for rule in rules:
        fires = (chosen < 0) & mask[:, choice_of(rule.card)]
        for condition in rule.when:
            fires &= condition.holds(view)
        chosen[fires] = choice_of(rule.card)
    return chosen


class RuleBot:
    """A bot that buys by ``RULES``, plays the Actions of ``PLAYS`` in the Action phase, plays all
    Treasures at once and answers every other decision uniformly at random (module docstring)."""

    RULES: tuple[Rule, ...] = ()
    PLAYS: tuple[str, ...] = ()

    def __init__(self, seed: int):
        self.uniform = Uniform(seed)
        self.plays = [choice_of(c) for c in self.PLAYS]

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = self.uniform(obs, mask)
        turn = (obs[:, _ASKER_KIND] == 0) & (obs[:, _STEP] == 0)
        phase = obs[:, _ASKER]
        stop = mask[:, STOP]
        act = turn & (phase == _ACTION)
        actions[act & stop] = STOP
        played = np.zeros(len(mask), np.bool_)
        for c in self.plays:
            take = act & ~played & mask[:, c]
            actions[take] = c
            played |= take
        treasure = turn & (phase == _TREASURE)
        actions[treasure & stop] = STOP
        actions[treasure & mask[:, PLAY_ALL]] = PLAY_ALL
        buy = np.flatnonzero(turn & (phase == _BUY))
        if len(buy):
            chosen = pick(self.RULES, obs[buy], mask[buy])
            actions[buy[chosen >= 0]] = chosen[chosen >= 0]
            actions[buy[(chosen < 0) & stop[buy]]] = STOP
        return actions


BIG_MONEY = (Rule("Province"), Rule("Gold"), Rule("Silver"))

# Greening: Duchy once 4 or fewer Provinces are left, Estate once 2 or fewer.
GREENING = (
    Rule("Province"),
    Rule("Duchy", PileAtMost("Province", 4)),
    Rule("Estate", PileAtMost("Province", 2)),
    Rule("Gold"),
    Rule("Silver"),
)


def with_terminal(card: str) -> tuple[Rule, ...]:
    """GREENING with one terminal card added below Gold: the first copy at any time, the second
    once the deck holds 16 cards."""
    return (
        *GREENING[:4],
        Rule(card, OwnAtMost(card, 0)),
        Rule(card, OwnAtMost(card, 1), OwnTotalAtLeast(16)),
        GREENING[4],
    )


class BigMoneyRule(RuleBot):
    """``policies.BigMoney`` as a rule: Province, Gold, Silver."""

    RULES = BIG_MONEY


class BigMoneyGreening(RuleBot):
    """Big Money with the usual endgame: Duchy at 4 Provinces left or fewer, Estate at 2 or fewer."""

    RULES = GREENING


class BigSmithy(RuleBot):
    """Greening Big Money that also buys Smithy (a terminal that draws 3) and plays it."""

    RULES = with_terminal("Smithy")
    PLAYS = ("Smithy",)


class BigMilitia(RuleBot):
    """Greening Big Money that also buys Militia (a terminal worth 2 coins, which makes the other
    player discard to 3) and plays it."""

    RULES = with_terminal("Militia")
    PLAYS = ("Militia",)
