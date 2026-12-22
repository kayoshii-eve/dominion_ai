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

``FixedBot`` answers those other decisions from the row and the mask alone (``CardAnswers``), so
its answers, and with them a solitaire result, do not depend on how rows are grouped into calls.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from dominion import layout
from dominion._core import FIRST_CARD, STOP, card_number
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
        self.other = Uniform(seed)
        self.plays = [choice_of(c) for c in self.PLAYS]

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = self.other(obs, mask)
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


# The cards of the six kingdoms of ``dominion.solitaire.SETS`` and the basic cards: cost in coins.
_COST = {
    "Curse": 0, "Copper": 0, "Estate": 2, "Silver": 3, "Duchy": 5, "Gold": 6, "Province": 8,
    "Cellar": 2, "Chapel": 2, "Moat": 2, "Harbinger": 3, "Merchant": 3, "Vassal": 3, "Village": 3,
    "Workshop": 3, "Bureaucrat": 4, "Gardens": 4, "Militia": 4, "Moneylender": 4, "Poacher": 4,
    "Remodel": 4, "Smithy": 4, "Throne Room": 4, "Bandit": 5, "Council Room": 5, "Festival": 5,
    "Laboratory": 5, "Library": 5, "Market": 5, "Mine": 5, "Sentry": 5, "Witch": 5, "Artisan": 6,
}  # fmt: skip
_CARDS = {card_number(name): name for name in _COST}
# Cards that only give points: no solitaire goal counts points, so in a deck they are dead weight.
_DEAD = ("Curse", "Province", "Duchy", "Estate", "Gardens")
_CARD = layout.FIELDS["card"]
_KNOWN = layout.FIELDS["known"]
_VIEWER = layout.FIELDS["viewer"].offset
_DECK = layout.FIELDS["deck_position"]
_HAND = layout.ZONES.index("hand0")
_TRASH_MODE, _BACK_MODE, _FIRST_MODE = 0, 2, 0  # Sentry's two decisions


def _worst(name: str) -> tuple[int, int]:
    """Sort key: the card a discard gives up first comes first."""
    return (_DEAD.index(name), 0) if name in _DEAD else (len(_DEAD) + (name != "Copper"), _COST[name])


class CardAnswers:
    """One fixed answer for every decision inside a card of the six kingdoms, a function of the
    row and the mask. ``rules`` choose the gains (Workshop, Artisan, Remodel), ``plays`` the
    Action to double or to put on the deck. Any decision without an answer here takes Stop, or
    else the lowest legal entry; so Moat, whose reaction the turn structure asks, is never
    revealed.

    A set is picked one card at a time and the row does not show the picks so far, so each answer
    is the first wanted card the mask still offers, in the row's card order.

    With ``gives_up_provinces`` a Province is dead weight like any other victory card. Without it,
    Chapel and Sentry trash none, and Remodel trashes one only when the hand has nothing else.
    """

    def __init__(self, rules: tuple[Rule, ...], plays: tuple[str, ...], gives_up_provinces: bool = True):
        self.rules, self.plays = rules, plays
        self.gives_up_provinces = gives_up_provinces
        self.trashable = tuple(c for c in _DEAD if gives_up_provinces or c != "Province")

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = mask.argmax(axis=1).astype(np.int64)
        actions[mask[:, STOP]] = STOP
        for i in np.flatnonzero(obs[:, _ASKER_KIND] == 1):
            answer = self._card(obs[i : i + 1], mask[i : i + 1])
            if answer is not None:
                assert mask[i, answer], "an illegal fixed answer"
                actions[i] = answer
        return actions

    def _card(self, obs: np.ndarray, mask: np.ndarray) -> int | None:
        """The action index for one row whose asker is a card, or ``None`` for the default."""
        row = obs[0]
        asker, step, viewer = _CARDS.get(int(row[_ASKER])), int(row[_STEP]), int(row[_VIEWER])
        cards = row[_CARD.offset : _CARD.offset + _CARD.length].tolist()
        known = row[_KNOWN.offset : _KNOWN.offset + _KNOWN.length].reshape(_KNOWN.shape)
        legal = set(np.flatnonzero(mask[0]).tolist())
        names = [_CARDS.get(c) for c in cards]
        hand = {n: k for n, k in zip(names, known[_HAND + viewer].tolist()) if n}
        pile = {n: k for n, k in zip(names, known[_SUPPLY].tolist()) if n}
        offered = [n for n, c in zip(names, cards) if n and FIRST_CARD + c in legal]

        def first(*wanted: str) -> int | None:
            return next((choice_of(n) for n in wanted if n in offered), None)

        def stop_or(answer: int | None) -> int | None:
            return answer if answer is not None else (STOP if STOP in legal else None)

        def unwanted(*cards: str) -> int | None:
            return stop_or(next((choice_of(n) for n in offered if n in cards), None))

        def spare_copper() -> tuple[str, ...]:
            """Copper is dead weight once the other Treasures are worth 3 coins."""
            view = View(obs)
            other = 2 * view.own_count("Silver")[0] + 3 * view.own_count("Gold")[0]
            return ("Copper",) if other >= 3 else ()

        def gain() -> int | None:
            """The rules' pick, else Silver, else the card of the smallest pile."""
            chosen = int(pick(self.rules, obs, mask)[0])
            if chosen >= 0:
                return chosen
            return first("Silver") or first(*sorted(offered, key=lambda n: pile[n]))

        match asker, step:
            case "Cellar", _:
                return unwanted(*_DEAD)
            case "Chapel", _:
                return unwanted(*self.trashable, *spare_copper())
            case "Moneylender", _:
                return stop_or(first("Copper"))
            case "Mine", 0:
                upgrades = [c for c, up in (("Silver", "Gold"), ("Copper", "Silver")) if pile.get(up)]
                return stop_or(first(*upgrades))
            case "Mine", _:
                return first("Gold", "Silver", "Copper")
            case "Remodel", 0:
                # A Province or a Gold turned into a Province is one more Province gained.
                to_province = ("Province", "Gold") if self.gives_up_provinces else ("Gold",)
                to_province = to_province if pile.get("Province") else ()
                rest = sorted(offered, key=lambda n: _COST[n])
                return first(*to_province, "Duchy", "Curse", "Estate", "Copper", *rest)
            case "Remodel", _:
                return first("Province") or gain()
            case "Workshop", _:
                return gain()
            case "Artisan", 0:
                return gain()
            case "Artisan", _:
                return first(*self.plays, "Copper", "Silver", "Gold", *offered)
            case "Harbinger", _:
                return stop_or(first("Gold", *self.plays, "Silver"))
            case "Throne Room", _:
                return stop_or(first(*self.plays))
            case "Vassal", _:
                return first(*offered)
            case "Library", _:  # set the drawn Action aside and draw on
                return first(*offered)
            case "Militia", _:
                return first(*sorted(offered, key=_worst))
            case "Poacher", _:
                empty = sum(1 for n in pile.values() if n == 0)
                held = sorted((n for n, k in hand.items() for _ in range(k)), key=_worst)
                wanted = set(held[:empty])
                return stop_or(next((choice_of(n) for n in offered if n in wanted), None) or first(*offered))
            case "Sentry", 0:
                # The row is the same before the first and the second card when the first was
                # kept, so both answers read the top card alone.
                top = _CARDS.get(int(row[_DECK.offset + viewer * _DECK.shape[1]]))
                return _TRASH_MODE if top in self.trashable or top in spare_copper() else _BACK_MODE
            case "Sentry", _:
                return _FIRST_MODE
        return None


class FixedBot(RuleBot):
    """A ``RuleBot`` with its own buy rules and play order whose every answer is a function of
    the row and the mask (``CardAnswers``), so it takes no seed."""

    def __init__(self, rules: tuple[Rule, ...], plays: tuple[str, ...], gives_up_provinces: bool = True):
        self.RULES, self.PLAYS = tuple(rules), tuple(plays)
        super().__init__(0)
        self.other = CardAnswers(self.RULES, self.PLAYS, gives_up_provinces)
