"""How strong a player is and how it plays (docs/design/selfplay-base.md, section 6). NumPy only."""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

import numpy as np

from dominion.selfplay.collect import Player
from dominion.selfplay.kingdoms import Kingdom

Policy = Callable[[np.ndarray, np.ndarray], np.ndarray]
"""``(obs, mask) -> actions``, as the fixed bots of ``dominion.bots`` answer."""


@dataclass(frozen=True)
class Habits:
    """How the measured player played, over its games."""

    chapel: float  # share of games with Chapel in the kingdom where it played one
    village: float  # the same for Village
    actions_a_turn: float  # Action cards played a turn of its own
    first_province: float  # its own turn of its first Province, over games with one


@dataclass(frozen=True)
class Report:
    """``pairs`` of games, each pair one kingdom and one seed with the seats swapped. ``rate`` counts a
    tie as half a win. ``low`` and ``high`` bound its 95% interval over the kingdoms, not the games:
    games of one kingdom are not independent."""

    pairs: int
    rate: float
    low: float
    high: float
    capped: int
    habits: Habits


def versus(player: Player, other: Player | Policy, kingdoms: Sequence[Kingdom], pairs: int, seed: int) -> Report:
    """``pairs`` pairs on each of ``kingdoms``; both players take their most likely action."""
    raise NotImplementedError
