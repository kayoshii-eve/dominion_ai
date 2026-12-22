"""From engine rows to the arrays the network reads. NumPy only.

A feature batch (``Features``) holds ``n`` decisions, each from the deciding player's own row, in
three parts. ``k`` is the largest number of kinds (``kinds``) of the batch's games, at most 63,
so batches of different games can differ in ``k``.

Card slots, one per kind of the row's game, in the row's order:

    card          (n, k)             int64    card number; 0 in an absent slot
    trait         (n, k)             int64    card number of the Trait on the kind's pile; NO_CARD
                                              when there is none
    counts        (n, k, 18)         float32  cards of the kind / 10: the 16 zones of ``layout.ZONES``,
                                              then the other player's ``unknown`` cards; then the
                                              times the kind was played this turn / 10
    present       (n, k)             bool     false past the game's kinds

Context:

    context       (n, CONTEXT)       float32  phase one-hot (6), asker_kind, step / 10, own turn / 10,
                                              legal_len / 10, the viewer's seat, whether the turn is
                                              the viewer's, whether the decision is the viewer's by
                                              the rules (false under Possession), Actions and Buys
                                              left / 10, coins to spend / 10, Potions left / 10,
                                              size of the 16 zones / 10
    context_card  (n, 2)             int64    the card that asks, and the top of the viewer's
                                              discard pile; NO_CARD when there is none

Legal actions:

    mask          (n, ACTIONS)       bool     the caller's mask itself, not a copy

Zones are ordered from the viewer: a ``*0`` column is the viewer's own zone and a ``*1`` column
the other player's, whichever seat the viewer takes. Own turn counts from 1 and is exact in a
game without extra turns. The engine stops Actions, Buys, Potions and the times played at 255, and
the coins are stopped there too. ``deck_position`` and the other fields of a row are left out.
"""

from __future__ import annotations

from typing import Any, NamedTuple

import numpy as np

from dominion import ACTIONS, FIRST_CARD, layout

CARDS = ACTIONS - FIRST_CARD
NO_CARD = CARDS
SCALE = np.float32(10)
MOST = 255

_TURN = ("turn_actions", "turn_buys", "turn_coins", "turn_potions")
COUNTS = len(layout.ZONES) + 2
CONTEXT = len(layout.PHASES) + 7 + len(_TURN) + len(layout.ZONES)


def _other_seat(zone: str) -> int:
    swapped = zone[:-1] + {"0": "1", "1": "0"}.get(zone[-1], zone[-1])
    return layout.ZONES.index(swapped)


# ``_ORDER[viewer]`` lists the row's zones in the order of ``layout.ZONES`` seen from ``viewer``.
_ORDER = np.array([range(len(layout.ZONES)), [_other_seat(z) for z in layout.ZONES]], np.intp)


class Features(NamedTuple):
    """A feature batch (module docstring): NumPy arrays here, tensors after ``net.to_torch``."""

    card: Any
    trait: Any
    counts: Any
    present: Any
    context: Any
    context_card: Any
    mask: Any


def featurize(obs: np.ndarray, mask: np.ndarray) -> Features:
    """The feature batch of rows ``obs`` ``(n, OBS_LEN)`` with legal entries ``mask``."""
    n = len(obs)
    rows = np.arange(n)
    viewer = layout.get(obs, "viewer").astype(np.intp)
    order = _ORDER[viewer]
    kinds = layout.get(obs, "kinds")
    k = int(kinds.max(initial=0))
    present = np.arange(k) < kinds[:, None]

    card = np.maximum(layout.get(obs, "card")[:, :k], 0).astype(np.int64)
    pile_trait = layout.get(obs, "pile_trait")[:, :k]
    trait = np.where(present & (pile_trait >= 0), pile_trait, NO_CARD).astype(np.int64)
    counts = np.empty((n, k, COUNTS), np.float32)
    counts[:, :, :-2] = layout.get(obs, "known")[rows[:, None], order, :k].swapaxes(1, 2)
    counts[:, :, -2] = layout.get(obs, "unknown")[:, :k]
    counts[:, :, -1] = layout.get(obs, "turn_played")[:, :k]
    counts /= SCALE

    context = np.zeros((n, CONTEXT), np.float32)
    context[rows, layout.get(obs, "phase")] = 1
    asker_kind = layout.get(obs, "asker_kind")
    turn = layout.get(obs, "turn_number").astype(np.int64)
    numbers = context[:, len(layout.PHASES) : -len(layout.ZONES)]
    numbers[:, 0] = asker_kind
    numbers[:, 1] = layout.get(obs, "step") / SCALE
    numbers[:, 2] = (turn + 1 - viewer) // 2 / SCALE
    numbers[:, 3] = layout.get(obs, "legal_len") / SCALE
    numbers[:, 4] = viewer
    numbers[:, 5] = layout.get(obs, "turn_player") == viewer
    numbers[:, 6] = layout.get(obs, "subject") == viewer
    for column, name in enumerate(_TURN, 7):
        numbers[:, column] = np.minimum(layout.get(obs, name), MOST) / SCALE
    context[:, -len(layout.ZONES) :] = layout.get(obs, "size")[rows[:, None], order] / SCALE

    context_card = np.empty((n, 2), np.int64)
    context_card[:, 0] = np.where(asker_kind == 1, layout.get(obs, "asker"), NO_CARD)
    top = layout.get(obs, "discard_top")[rows, viewer]
    context_card[:, 1] = np.where(top >= 0, top, NO_CARD)

    return Features(card, trait, counts, present, context, context_card, mask)
