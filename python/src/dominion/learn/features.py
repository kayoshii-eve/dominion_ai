"""From engine rows to the arrays the network reads. NumPy only.

A feature batch (``Features``) holds ``n`` decisions, each from the deciding player's own row, in
three parts. ``k`` is the largest number of kinds (``kinds``) of the batch's games, at most 63,
so batches of different games can differ in ``k``.

Card slots, one per kind of the row's game, in the row's order:

    card          (n, k)             int64    card number; 0 in an absent slot
    counts        (n, k, 17)         float32  cards of the kind / 10: the 16 zones of ``ZONE_NAMES``,
                                              then the other player's ``unknown`` cards
    present       (n, k)             bool     false past the game's kinds

Context:

    context       (n, CONTEXT)       float32  phase one-hot (6), asker_kind, step / 10, own turn / 10,
                                              legal_len / 10, the viewer's seat, whether the turn is
                                              the viewer's, whether the decision is the viewer's by
                                              the rules (false under Possession), size of the 16
                                              zones / 10
    context_card  (n, 2)             int64    the card that asks, and the top of the viewer's
                                              discard pile; NO_CARD when there is none

Legal actions:

    mask          (n, ACTIONS)       bool     the caller's mask itself, not a copy

Zones are ordered from the viewer: a ``*0`` column is the viewer's own zone and a ``*1`` column
the other player's, whichever seat the viewer takes. Own turn counts from 1 and is exact in a
game without extra turns. ``deck_position`` and the other fields of a row are left out.
"""

from __future__ import annotations

from typing import Any, NamedTuple

import numpy as np

from dominion import ACTIONS, FIRST_CARD, layout

CARDS = ACTIONS - FIRST_CARD
NO_CARD = CARDS
SCALE = np.float32(10)

ZONE_NAMES: tuple[str, ...] = tuple(layout.ZONES)
COUNTS = len(ZONE_NAMES) + 1
CONTEXT = len(layout.PHASES) + 7 + len(ZONE_NAMES)


def _other_seat(zone: str) -> int:
    swapped = zone[:-1] + {"0": "1", "1": "0"}.get(zone[-1], zone[-1])
    return ZONE_NAMES.index(swapped)


# ``_ORDER[viewer]`` lists the row's zones in the order of ``ZONE_NAMES`` seen from ``viewer``.
_ORDER = np.array([range(len(ZONE_NAMES)), [_other_seat(z) for z in ZONE_NAMES]], np.intp)


class Features(NamedTuple):
    """A feature batch (module docstring): NumPy arrays here, tensors after ``net.to_torch``."""

    card: Any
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
    counts = np.empty((n, k, COUNTS), np.float32)
    counts[:, :, :-1] = layout.get(obs, "known")[rows[:, None], order, :k].swapaxes(1, 2)
    counts[:, :, -1] = layout.get(obs, "unknown")[:, :k]
    counts /= SCALE

    context = np.zeros((n, CONTEXT), np.float32)
    context[rows, layout.get(obs, "phase")] = 1
    asker_kind = layout.get(obs, "asker_kind")
    turn = layout.get(obs, "turn_number").astype(np.int64)
    numbers = context[:, len(layout.PHASES) : -len(ZONE_NAMES)]
    numbers[:, 0] = asker_kind
    numbers[:, 1] = layout.get(obs, "step") / SCALE
    numbers[:, 2] = (turn + 1 - viewer) // 2 / SCALE
    numbers[:, 3] = layout.get(obs, "legal_len") / SCALE
    numbers[:, 4] = viewer
    numbers[:, 5] = layout.get(obs, "turn_player") == viewer
    numbers[:, 6] = layout.get(obs, "subject") == viewer
    context[:, -len(ZONE_NAMES) :] = layout.get(obs, "size")[rows[:, None], order] / SCALE

    context_card = np.empty((n, 2), np.int64)
    context_card[:, 0] = np.where(asker_kind == 1, layout.get(obs, "asker"), NO_CARD)
    top = layout.get(obs, "discard_top")[rows, viewer]
    context_card[:, 1] = np.where(top >= 0, top, NO_CARD)

    return Features(card, counts, present, context, context_card, mask)
