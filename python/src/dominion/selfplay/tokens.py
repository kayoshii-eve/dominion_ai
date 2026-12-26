"""From engine rows to what the network reads (docs/design/selfplay-base.md). NumPy only.

A row becomes one scene row and one row a card kind of the game, ``k`` the most of any row of the
batch; the landscapes of a game follow its kinds as card rows. Everything is from the deciding
player's own row, and "me" is that player whichever seat it takes.

A legal action names where its score is read, so a new kind of decision needs no new output.
"""

from __future__ import annotations

from typing import Any, NamedTuple

import numpy as np

from dominion import FIRST_CARD, layout
from dominion._core import ACTIONS, card_name, card_number

CARDS = ACTIONS - FIRST_CARD
NO_CARD = CARDS
"""The card number of a card row that is absent."""

LOOK = 5
"""Deck positions from the top that a card row names one by one: the next hand."""

_PLACES = ("hand", "deck", "discard", "in_play", "aside")
CARD_NUMBERS: tuple[str, ...] = (
    *(f"{who}_{place}" for who in ("me", "other") for place in _PLACES),
    "supply",
    "trash",
    "other_unknown",
    *(f"{who}_deck_{i}" for who in ("me", "other") for i in range(LOOK)),
    *(f"{who}_deck_below" for who in ("me", "other")),
    *(f"{who}_discard_top" for who in ("me", "other")),
    "played_this_turn",
    "asks",
    "picked",
    "hand_shown",
    "discard_shown",
    "owed",
    "owed_at",
)
"""The columns of ``Tokens.card_numbers``. Cards are counted in tens, but the facts below, which are
one or two cards as a rule, as they are. ``bench/facts.py`` asks whether a hand shows such a card: on
8,192 positions a network given the counts in tens learnt them by heart in three seeds of three, and
given them as they are in one of three. ``other_unknown`` is the other
player's cards whose place the deciding player cannot tell. ``deck_i`` is 1 when the player knows
this card is ``i`` from the top of that deck; ``deck_below`` adds ``2 ** -(d - LOOK)`` for each known
one at position ``d > LOOK`` from the top, so it also says where they are. ``picked`` is the cards
already chosen in the decision in progress; ``hand_shown`` and ``discard_shown`` are the deciding
player's own cards there that the other player knows of; ``owed`` is the plays effects in progress
still owe of the card, and ``owed_at`` adds ``2 ** -i`` for each of them with ``i`` owed plays before it
(the next is 1), for the first 15 plays owed, so two orders of them differ."""

_MODES = layout.FIELDS["answered"].length
SCENE_NUMBERS: tuple[str, ...] = (
    "own_turn", "actions", "buys", "coins", "bought", "mine", "seat", "other_hand", "other_deck", "my_points",
    "other_points",
    *(f"answered_{m}" for m in range(_MODES)),
    *(f"{who}_deck_{i}_shown" for who in ("me", "other") for i in (*range(LOOK), "below")),
)
"""The columns of ``Tokens.scene_numbers``. Points are of the cards the player owns, base set and Intrigue.
``answered_m`` is how often mode ``m`` was chosen in the effect that asks. ``deck_i_shown`` is 1 when
the player who is not deciding has seen the card ``i`` from the top of that deck, known to the deciding
player or not; ``deck_below_shown`` adds ``2 ** -(d - LOOK)`` for each seen one deeper."""

FACTS: tuple[str, ...] = (
    "picked", "hand_shown", "discard_shown", "owed", "owed_at",
    *SCENE_NUMBERS[SCENE_NUMBERS.index("answered_0") :],
)  # fmt: skip
"""The columns of the facts that row version 7 brought. A network reads them with
``net.NetConfig.facts``; without it, what it is given does not depend on them."""

GOAL: tuple[str, ...] = ("provinces", "points", "piles", "piles_ahead", "need", "short", "left", "empty")
"""The goal of a one-player game, at the end of ``Tokens.scene_numbers`` and all 0 without one: its kind, the
points it needs and those still short, in 48; the cards in the three lowest piles, in 24; piles empty, in 3.
A network that does not know them reads the columns before."""


def write_goal(obs: np.ndarray, goal: np.ndarray) -> None:
    """Writes kind + 1, need, points so far, cards left and empty piles into slots of the trash that no kind
    of card has; ``obs`` must be a copy that only ``tokenize`` reads."""
    if layout.get(obs, "kinds").max() > layout.FIELDS["card"].length - goal.shape[1]:
        raise ValueError("a game with so many kinds has no room for a goal")
    layout.get(obs, "known")[:, layout.ZONES.index("trash"), -goal.shape[1] :] = goal


def _goal(obs: np.ndarray) -> np.ndarray:
    kind, need, value, left, empty = layout.get(obs, "known")[:, layout.ZONES.index("trash"), -5:].astype(np.float32).T
    room = layout.get(obs, "kinds") <= layout.FIELDS["card"].length - 5
    out = np.zeros((len(obs), len(GOAL)), np.float32)
    for k in range(4):
        out[:, k] = kind == k + 1
    out[:, 4:] = np.stack([need / 48, np.maximum(need - value, 0) / 48, left / 24, empty / 3], 1)
    return out * (room & (kind > 0))[:, None]


MISSING: tuple[str, ...] = ("given",)
"""Columns of ``card_numbers`` and fields of ``Tokens`` that nothing fills. ``given`` is the mode
answered last, plus 1: a row does not say which of the answered modes came last. It says how often
each was chosen (``answered_m``)."""

STEPS = 32
"""Values of a decision's ``step`` that have a vector of their own."""


_SCALE = np.float32(10)
# Every place a player owns cards in: the ones a card row shows first.
_OWNED = (*_PLACES, "tavern", "possessed_trash")
_ZONES = np.array([[layout.ZONES.index(f"{z}{seat}") for z in _OWNED] for seat in (0, 1)], np.intp)
_FIXED = (("Estate", 1), ("Duchy", 3), ("Province", 6), ("Curse", -1), ("Harem", 2), ("Mill", 1), ("Nobles", 2))
_POINTS = {card_number(c): p for c, p in _FIXED}
_DUKE, _DUCHY = card_number("Duke"), card_number("Duchy")
_GARDENS = card_number("Gardens")
_COLUMN = {name: i for i, name in enumerate(CARD_NUMBERS)}
_SCENE = {name: i for i, name in enumerate(SCENE_NUMBERS)}
# Entry x is the sum of 2 ** -i over the bits i that x has: exact in float32 for the rows' 15 bits.
_PLACED = (((np.arange(1 << 15)[:, None] >> np.arange(15)) & 1) @ (0.5 ** np.arange(15))).astype(np.float32)

OWNERS = np.zeros((len(CARD_NUMBERS), 2), np.float32)
"""``card_numbers @ OWNERS`` is ``(n, k, 2)``: the tens of each card that the deciding player and the other own."""
OWNERS[[_COLUMN[f"me_{place}"] for place in _PLACES], 0] = 1
OWNERS[[*(_COLUMN[f"other_{place}"] for place in _PLACES), _COLUMN["other_unknown"]], 1] = 1


class Tokens(NamedTuple):
    """``n`` decisions: NumPy arrays here, tensors after ``net.to_torch``."""

    card: Any  # (n, k) int64, card number; NO_CARD where the row is absent
    card_numbers: Any  # (n, k, len(CARD_NUMBERS)) float32
    scene_numbers: Any  # (n, len(SCENE_NUMBERS) + len(GOAL)) float32
    phase: Any  # (n,) int64, phase of the turn
    step: Any  # (n,) int64, which question of the asker
    given: Any  # (n,) int64, the mode the asker was just answered with, plus 1; 0 for none
    action: Any  # (n, a) int64, the legal actions as engine action indices, ascending; -1 past the last
    read: Any  # (n, a) int64, where the action's score is read: a mode or Stop at its own index,
    # a card at FIRST_CARD + its card row; 0 past the last


def tokenize(obs: np.ndarray, mask: np.ndarray) -> Tokens:
    """The tokens of rows ``obs`` ``(n, OBS_LEN)`` with legal entries ``mask`` ``(n, ACTIONS)``.
    ``ValueError`` for a legal card that has no card row in its game."""
    n = len(obs)
    rows = np.arange(n)
    me = layout.get(obs, "viewer").astype(np.intp)
    seats = np.stack([me, 1 - me], 1)
    kinds = layout.get(obs, "kinds").astype(np.intp)
    lands = layout.get(obs, "landscapes")
    k = int((kinds + (lands >= 0).sum(1)).max(initial=0))

    card = np.full((n, k), NO_CARD, np.int64)
    at = min(k, layout.FIELDS["card"].length)
    raw = layout.get(obs, "card")[:, :at]
    card[:, :at] = np.where(raw >= 0, raw, NO_CARD)
    r, j = np.nonzero(lands >= 0)
    card[r, kinds[r] + j] = lands[r, j]

    numbers = np.zeros((n, k, len(CARD_NUMBERS)), np.float32)
    known = layout.get(obs, "known")[:, :, :at]
    places = known[rows[:, None, None], _ZONES[seats]].astype(np.float32)  # (n, 2, places, at)
    unknown = layout.get(obs, "unknown")[:, :at].astype(np.float32)
    counts = numbers[:, :at]
    counts[:, :, : 2 * len(_PLACES)] = places[:, :, : len(_PLACES)].reshape(n, 2 * len(_PLACES), at).swapaxes(1, 2)
    counts[:, :, _COLUMN["supply"]] = known[:, layout.ZONES.index("supply")]
    counts[:, :, _COLUMN["trash"]] = known[:, layout.ZONES.index("trash")]
    counts[:, :, _COLUMN["other_unknown"]] = unknown
    counts[:, :, _COLUMN["played_this_turn"]] = layout.get(obs, "turn_played")[:, :at]
    numbers /= _SCALE
    for column, field in (("picked",) * 2, ("hand_shown",) * 2, ("discard_shown",) * 2, ("owed", "plays_owed")):
        counts[:, :, _COLUMN[column]] = layout.get(obs, field)[:, :at]
    counts[:, :, _COLUMN["owed_at"]] = _PLACED[layout.get(obs, "owed_at")[:, :at]]

    size = layout.get(obs, "size")[rows[:, None, None], _ZONES[seats]].astype(np.float32)
    deepest = int(size[:, :, _PLACES.index("deck")].max(initial=0))
    decks = layout.get(obs, "deck_position")[rows[:, None], seats, :deepest]
    r, who, depth = np.nonzero(decks >= 0)
    slot = _slots(card[r], decks[r, who, depth])
    below = depth >= LOOK
    column = np.where(below, _COLUMN["me_deck_below"] + who, _COLUMN["me_deck_0"] + who * LOOK + depth)
    weight = np.where(below, np.ldexp(1.0, LOOK - 1 - depth), 1.0).astype(np.float32)
    np.add.at(numbers, (r, slot, column), weight)

    top = layout.get(obs, "discard_top")[rows[:, None], seats]
    r, who = np.nonzero(top >= 0)
    numbers[r, _slots(card[r], top[r, who]), _COLUMN["me_discard_top"] + who] = 1
    asker = np.where(layout.get(obs, "asker_kind") == 1, layout.get(obs, "asker"), NO_CARD)
    numbers[:, :, _COLUMN["asks"]] = (card == asker[:, None]) & (card != NO_CARD)

    owned = places.sum(2)
    owned[:, 1] += unknown
    points = sum(p * (owned * (raw == c)[:, None]).sum(2) for c, p in _POINTS.items())
    points += (owned * (raw == _GARDENS)[:, None]).sum(2) * (owned.sum(2) // 10)
    points += (owned * (raw == _DUKE)[:, None]).sum(2) * (owned * (raw == _DUCHY)[:, None]).sum(2)

    number = layout.get(obs, "turn_number").astype(np.int64)
    scene = np.empty((n, len(SCENE_NUMBERS)), np.float32)
    scene[:, 0] = (number + 1 - me) // 2 / _SCALE
    for i, name in enumerate(("turn_actions", "turn_buys", "turn_coins"), 1):
        scene[:, i] = layout.get(obs, name) / _SCALE
    scene[:, 4] = layout.get(obs, "turn_bought")
    scene[:, 5] = layout.get(obs, "turn_player") == me
    scene[:, 6] = me
    scene[:, 7] = size[:, 1, _PLACES.index("hand")] / _SCALE
    scene[:, 8] = size[:, 1, _PLACES.index("deck")] / _SCALE
    scene[:, 9:11] = points / _SCALE
    first = _SCENE["answered_0"]
    scene[:, first : first + _MODES] = layout.get(obs, "answered")
    shown = layout.get(obs, "deck_shown")[rows[:, None], seats].astype(np.int64)  # (n, 2) bits from the top
    first = _SCENE["me_deck_0_shown"]
    decks_shown = scene[:, first:].reshape(n, 2, LOOK + 1)
    decks_shown[:, :, :LOOK] = (shown[:, :, None] >> np.arange(LOOK)) & 1
    decks_shown[:, :, LOOK] = _PLACED[shown >> LOOK] / 2

    r, index = np.nonzero(mask)
    many = np.bincount(r, minlength=n)
    column = np.arange(len(r)) - np.repeat(np.cumsum(many) - many, many)
    action = np.full((n, int(many.max(initial=0))), -1, np.int64)
    read = np.zeros(action.shape, np.int64)
    action[r, column] = index
    read[r, column] = index
    is_card = index >= FIRST_CARD
    r, column, index = r[is_card], column[is_card], index[is_card]
    read[r, column] = FIRST_CARD + _slots(card[r], index - FIRST_CARD)

    phase = layout.get(obs, "phase").astype(np.int64)
    step = np.minimum(layout.get(obs, "step"), STEPS - 1).astype(np.int64)
    scene = np.hstack([scene, _goal(obs)])
    return Tokens(card, numbers, scene, phase, step, np.zeros(n, np.int64), action, read)


def _slots(cards: np.ndarray, wanted: np.ndarray) -> np.ndarray:
    """Where ``wanted[j]`` is in row ``cards[j]``."""
    same = cards == wanted[:, None]
    if not same.any(1).all():
        missing = int(wanted[~same.any(1)][0])
        raise ValueError(f"{card_name(missing)} is named by a row but is neither a kind nor a landscape of its game")
    return same.argmax(1)
