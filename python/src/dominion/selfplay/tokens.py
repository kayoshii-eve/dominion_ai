"""From engine rows to the tokens the network reads (docs/design/selfplay-base.md). NumPy only.

A row becomes ``GLOBALS + k + e`` tokens: the turn, the deciding player, the other player and the
decision, then one token a card kind the deciding player knows to be in the game, then one token an
effect in progress or waiting; ``k`` and ``e`` are the most of any row of the batch. The landscapes
of a game follow its kinds as card tokens. Everything is from the deciding player's own row, and
"me" is that player whichever seat it takes.

A legal action names the token it points to, so a new kind of decision needs no new output.
"""

from __future__ import annotations

from typing import Any, NamedTuple

import numpy as np

from dominion import FIRST_CARD, layout
from dominion._core import ACTIONS, card_name, card_number

CARDS = ACTIONS - FIRST_CARD
NO_CARD = CARDS
"""The card number that stands for "no card" in ``Tokens.asker``."""

TURN, ME, OTHER, DECISION = range(4)
GLOBALS = 4
"""Tokens before the first card token."""

LOOK = 5
"""Deck positions from the top that a card token names one by one: the next hand."""

_PLACES = ("hand", "deck", "discard", "in_play", "tavern", "aside", "possessed_trash")
CARD_NUMBERS: tuple[str, ...] = (
    *(f"{who}_{place}" for who in ("me", "other") for place in _PLACES),
    "supply",
    "trash",
    "other_unknown",
    *(f"{who}_owned" for who in ("me", "other")),
    *(f"{who}_deck_{i}" for who in ("me", "other") for i in range(LOOK)),
    *(f"{who}_deck_below" for who in ("me", "other")),
    *(f"{who}_discard_top" for who in ("me", "other")),
    "played_this_turn",
    "asks",
    "picked",
    "me_hand_shown",
)
"""The columns of ``Tokens.card_numbers``. Cards are counted in tens. ``other_unknown`` is the other
player's cards whose place the deciding player cannot tell; ``owned`` is every card of the player,
those included. ``deck_i`` is 1 when the player knows this card is ``i`` from the top of that deck
and ``deck_below`` counts the known ones deeper than ``LOOK``. ``picked`` is the cards already chosen
in the decision in progress and ``me_hand_shown`` the player's own hand cards the other player knows
of: encoding version 5 carries neither, so both are 0 there and two decisions that differ only in
them look the same (unit 1b of the design)."""

PLAYER_NUMBERS: tuple[str, ...] = ("hand", "deck", "discard", "in_play", "owned", "points", "seat", "debt")
"""The columns of ``Tokens.player_numbers``. ``points`` is of the cards the player owns, base set."""

TURN_NUMBERS: tuple[str, ...] = (
    "own_turn", "turns_to_cap", "actions", "buys", "coins", "potions", "bought", "mine", "empty_piles", "provinces",
)
"""The columns of ``Tokens.turn_numbers``. ``turns_to_cap`` is the turns left before the game is
cut and scored, in hundreds."""

STEPS = 32
"""Values of a decision's ``step`` that have a vector of their own."""

EFFECT_KINDS: tuple[str, ...] = (
    "again",  # the card is played ``times`` more, after what is above it is done
    "window",  # players may react to the event ``about`` at this moment
    "rest",  # the card's own instructions go on after what is above it
    "waits",  # it happens at a later moment, ``times`` times
    "stays",  # it only keeps the card in play
    "extra_turn",  # a turn that will be taken out of order
    "hidden_pile",  # ``times`` cards of kinds the deciding player does not know
    "more",  # ``times`` further effects for which there was no row
)
"""What ``Tokens.effect_kind`` numbers."""

MOMENTS: tuple[str, ...] = (
    "start_of_turn", "attack_played", "played", "action_resolved", "buy_phase_start", "gain", "trash", "discard",
    "shuffle", "cleanup_start", "turn_end",
)
"""What ``Tokens.effect_moment`` numbers: the engine's timings (``turn::When``), in its order."""

EFFECT_NUMBERS: tuple[str, ...] = ("mine", "times", "least", "most")
"""The columns of ``Tokens.effect_numbers``. ``least`` and ``most`` bound the cards still to pick or
draw. All but ``mine`` are in tens."""

EFFECT_ROWS = 8
"""Most effects of one row; when there are more, the last row is of kind ``more``. The order of the
effects is told by ``Tokens.effect_depth`` alone, not by their place in the arrays."""

SPLITS = 8
"""Values of ``Tokens.split``."""


_SCALE = np.float32(10)
_ZONES = np.array([[layout.ZONES.index(f"{z}{seat}") for z in _PLACES] for seat in (0, 1)], np.intp)
_POINTS = {card_number(c): p for c, p in (("Estate", 1), ("Duchy", 3), ("Province", 6), ("Curse", -1))}
_GARDENS, _PROVINCE = card_number("Gardens"), card_number("Province")
_COLUMN = {name: i for i, name in enumerate(CARD_NUMBERS)}


class Tokens(NamedTuple):
    """``n`` decisions: NumPy arrays here, tensors after ``net.to_torch``."""

    card: Any  # (n, k) int64, card number; NO_CARD where absent
    card_numbers: Any  # (n, k, len(CARD_NUMBERS)) float32
    present: Any  # (n, k) bool
    player_numbers: Any  # (n, 2, len(PLAYER_NUMBERS)) float32, me then the other player
    turn_numbers: Any  # (n, len(TURN_NUMBERS)) float32
    phase: Any  # (n,) int64, phase of the turn
    asker: Any  # (n,) int64, the card that asks; NO_CARD when the turn itself asks
    step: Any  # (n,) int64, which decision of the asker
    given: Any  # (n,) int64, the mode the asker was just answered with, plus 1; 0 for none
    action: Any  # (n, a) int64, the legal actions as engine action indices, ascending; -1 past the last
    target: Any  # (n, a) int64, the token each action points to: its card's or effect's, else DECISION
    effect_kind: Any  # (n, e) int64, of EFFECT_KINDS; -1 where absent
    effect_card: Any  # (n, e) int64, the card or landscape whose effect it is; NO_CARD for none
    effect_about: Any  # (n, e) int64, the card the event is about; NO_CARD for none
    effect_moment: Any  # (n, e) int64, of MOMENTS; -1 when it only waits for its turn in the order
    effect_depth: Any  # (n, e) int64, 0 for the effect that resolves next, 1 for the one under it; -1 when it waits
    effect_numbers: Any  # (n, e, len(EFFECT_NUMBERS)) float32
    split: Any  # (n,) int64, the coins in the player's first hand, plus 1; 0 when not known


def tokenize(obs: np.ndarray, mask: np.ndarray, turn_cap: int) -> Tokens:
    """The tokens of rows ``obs`` ``(n, OBS_LEN)`` with legal entries ``mask`` ``(n, ACTIONS)``, in a
    game cut after ``turn_cap`` turns of both seats together. ``ValueError`` for a legal card that is
    no token of its game.

    Encoding version 5 carries no effects, no earlier answer and no mark on the own hand, so ``e`` and
    ``given`` are 0. A row does not tell the first hand either: whoever plays the game fills in ``split``."""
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
    owned = places.sum(2)
    owned[:, 1] += unknown
    counts = numbers[:, :at]
    counts[:, :, : 2 * len(_PLACES)] = places.reshape(n, -1, at).swapaxes(1, 2)
    supply = known[:, layout.ZONES.index("supply")]
    counts[:, :, _COLUMN["supply"]] = supply
    counts[:, :, _COLUMN["trash"]] = known[:, layout.ZONES.index("trash")]
    counts[:, :, _COLUMN["other_unknown"]] = unknown
    counts[:, :, _COLUMN["me_owned"]] = owned[:, 0]
    counts[:, :, _COLUMN["other_owned"]] = owned[:, 1]
    counts[:, :, _COLUMN["played_this_turn"]] = layout.get(obs, "turn_played")[:, :at]

    size = layout.get(obs, "size")[rows[:, None, None], _ZONES[seats]].astype(np.float32)
    deepest = int(size[:, :, _PLACES.index("deck")].max(initial=0))
    decks = layout.get(obs, "deck_position")[rows[:, None], seats, :deepest]
    r, who, depth = np.nonzero(decks >= 0)
    slot = _slots(card[r], decks[r, who, depth])
    below = depth >= LOOK
    column = np.where(below, _COLUMN["me_deck_below"] + who, _COLUMN["me_deck_0"] + who * LOOK + depth)
    np.add.at(numbers, (r, slot, column), np.float32(1))
    numbers[:, :, : _COLUMN["me_deck_0"]] /= _SCALE
    numbers[:, :, _COLUMN["me_deck_below"] : _COLUMN["me_deck_below"] + 2] /= _SCALE
    numbers[:, :, _COLUMN["played_this_turn"]] /= _SCALE

    top = layout.get(obs, "discard_top")[rows[:, None], seats]
    r, who = np.nonzero(top >= 0)
    numbers[r, _slots(card[r], top[r, who]), _COLUMN["me_discard_top"] + who] = 1
    asker = np.where(layout.get(obs, "asker_kind") == 1, layout.get(obs, "asker"), NO_CARD).astype(np.int64)
    numbers[:, :, _COLUMN["asks"]] = (card == asker[:, None]) & (card != NO_CARD)

    total = owned.sum(2)
    points = sum(p * (owned * (raw == c)[:, None]).sum(2) for c, p in _POINTS.items())
    points += (owned * (raw == _GARDENS)[:, None]).sum(2) * (total // 10)
    player = np.empty((n, 2, len(PLAYER_NUMBERS)), np.float32)
    player[:, :, :4] = size[:, :, :4] / _SCALE
    player[:, :, 4] = total / _SCALE
    player[:, :, 5] = points / _SCALE
    player[:, :, 6] = seats
    player[:, :, 7] = layout.get(obs, "debt")[rows[:, None], seats] / _SCALE

    number = layout.get(obs, "turn_number").astype(np.int64)
    turn = np.empty((n, len(TURN_NUMBERS)), np.float32)
    turn[:, 0] = (number + 1 - me) // 2 / _SCALE
    turn[:, 1] = (turn_cap - number) / 100
    for i, name in enumerate(("turn_actions", "turn_buys", "turn_coins", "turn_potions"), 2):
        turn[:, i] = layout.get(obs, name) / _SCALE
    turn[:, 6] = layout.get(obs, "turn_bought")
    turn[:, 7] = layout.get(obs, "turn_player") == me
    turn[:, 8] = ((supply == 0) & (raw >= 0)).sum(1)
    turn[:, 9] = (supply * (raw == _PROVINCE)).sum(1) / _SCALE

    r, index = np.nonzero(mask)
    many = np.bincount(r, minlength=n)
    column = np.arange(len(r)) - np.repeat(np.cumsum(many) - many, many)
    action = np.full((n, int(many.max(initial=0))), -1, np.int64)
    target = np.full(action.shape, DECISION, np.int64)
    action[r, column] = index
    is_card = index >= FIRST_CARD
    r, column, index = r[is_card], column[is_card], index[is_card]
    target[r, column] = GLOBALS + _slots(card[r], index - FIRST_CARD)

    phase = layout.get(obs, "phase").astype(np.int64)
    step = np.minimum(layout.get(obs, "step"), STEPS - 1).astype(np.int64)
    none = np.zeros(n, np.int64)
    empty = np.zeros((n, 0), np.int64)
    effects = (empty, empty, empty, empty, empty, np.zeros((n, 0, len(EFFECT_NUMBERS)), np.float32))
    return Tokens(card, numbers, card != NO_CARD, player, turn, phase, asker, step, none, action, target, *effects, none)


def _slots(cards: np.ndarray, wanted: np.ndarray) -> np.ndarray:
    """Where ``wanted[j]`` is in row ``cards[j]``."""
    same = cards == wanted[:, None]
    if not same.any(1).all():
        missing = int(wanted[~same.any(1)][0])
        raise ValueError(f"{card_name(missing)} is named by a row but is neither a kind nor a landscape of its game")
    return same.argmax(1)
