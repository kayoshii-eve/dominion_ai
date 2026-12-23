"""From engine rows to the tokens the network reads (docs/design/selfplay-base.md). NumPy only.

A row becomes ``GLOBALS + k`` tokens: the turn, the deciding player, the other player and the
decision, then one token a card kind of the game, ``k`` the most of any row of the batch. The
landscapes of a game follow its kinds as card tokens. Everything is from the deciding player's own
row, and "me" is that player whichever seat it takes.

A legal action names the token it points to, so a new kind of decision needs no new output.
"""

from __future__ import annotations

from typing import Any, NamedTuple

import numpy as np

from dominion import FIRST_CARD, layout
from dominion._core import ACTIONS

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
)
"""The columns of ``Tokens.card_numbers``. Cards are counted in tens. ``other_unknown`` is the other
player's cards whose place the deciding player cannot tell; ``owned`` is every card of the player,
those included. ``deck_i`` is 1 when the player knows this card is ``i`` from the top of that deck
and ``deck_below`` counts the known ones deeper than ``LOOK``. ``picked`` is the cards already chosen
in the decision in progress: encoding version 5 does not carry them, so it is 0 there and two
decisions that differ only in it look the same (unit 1 of the design)."""

PLAYER_NUMBERS: tuple[str, ...] = ("hand", "deck", "discard", "in_play", "owned", "points", "seat", "debt")
"""The columns of ``Tokens.player_numbers``. ``points`` is of the cards the player owns, base set."""

TURN_NUMBERS: tuple[str, ...] = (
    "own_turn", "turns_to_cap", "actions", "buys", "coins", "potions", "bought", "mine", "empty_piles", "provinces",
)
"""The columns of ``Tokens.turn_numbers``. ``turns_to_cap`` is the turns left before the game is
cut and scored, in hundreds."""

STEPS = 32
"""Values of a decision's ``step`` that have a vector of their own."""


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
    action: Any  # (n, a) int64, the legal actions as engine action indices, ascending; -1 past the last
    target: Any  # (n, a) int64, the token each action points to: its card's, else DECISION


def tokenize(obs: np.ndarray, mask: np.ndarray, turn_cap: int) -> Tokens:
    """The tokens of rows ``obs`` ``(n, OBS_LEN)`` with legal entries ``mask`` ``(n, ACTIONS)``, in a
    game cut after ``turn_cap`` turns of both seats together. ``ValueError`` for a legal card that is
    no token of its game."""
    raise NotImplementedError
