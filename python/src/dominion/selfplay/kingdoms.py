"""The kingdoms of training and of evaluation (docs/design/selfplay-base.md, section 6)."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

BASE: tuple[str, ...] = (
    "Artisan", "Bandit", "Bureaucrat", "Cellar", "Chapel", "Council Room", "Festival", "Gardens", "Harbinger",
    "Laboratory", "Library", "Market", "Merchant", "Militia", "Mine", "Moat", "Moneylender", "Poacher", "Remodel",
    "Sentry", "Smithy", "Throne Room", "Vassal", "Village", "Witch", "Workshop",
)
HELD_OUT_CARDS: tuple[str, ...] = ("Festival", "Laboratory", "Moneylender", "Militia")
"""Cards no training game holds. Each does what several training cards do in other amounts, so the
effect table can say what it is; Chapel, Village, Smithy and Witch stay in training."""

Kingdom = tuple[str, ...]
"""Ten card names, ascending."""


@dataclass(frozen=True)
class Split:
    """``train`` is the pool training kingdoms are drawn from, and no drawn one is in ``new_sets``.
    ``new_sets`` are kingdoms of training cards never trained on together; each of ``new_cards``
    holds two of ``HELD_OUT_CARDS``."""

    train: tuple[str, ...]
    new_sets: tuple[Kingdom, ...]
    new_cards: tuple[Kingdom, ...]

    def draw(self, rng: np.random.Generator) -> Kingdom:
        """A training kingdom, each allowed set of ten equally likely."""
        raise NotImplementedError


def split(kingdoms: int = 100) -> Split:
    """The one split every run uses, with ``kingdoms`` kingdoms in each evaluation set. It depends on
    nothing but ``kingdoms``."""
    raise NotImplementedError
