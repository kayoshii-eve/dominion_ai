"""Way B's search (docs/design/selfplay-base.md, section 5): a tree over what the deciding player
sees, dealt again for every simulation. NumPy only; the network is a function the caller gives."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import NamedTuple, Protocol

import numpy as np

from dominion import Game


class Leaves(NamedTuple):
    """The network's answer to ``m`` rows, for each one's deciding player."""

    policy: np.ndarray  # (m, a) float32, probabilities over the legal actions, ascending
    value: np.ndarray  # (m,) float32, in -1..1


Evaluate = Callable[[np.ndarray, np.ndarray], Leaves]
"""``(obs, mask)`` of ``m`` leaves to their priors and values, one call of the network."""


@dataclass(frozen=True)
class SearchConfig:
    simulations: int = 32
    explore: float = 1.25  # the weight of the prior in PUCT
    blind: bool = False  # the other player's nodes choose by priors and visits alone
    paired: bool = False  # the n-th walk through a root action has the deal of the n-th through every other
    noise_share: float = 0.25  # of Dirichlet noise in the root's prior, in training only
    noise_total: float = 10.0  # the Dirichlet parameters' sum over the root's legal actions


class Searched(NamedTuple):
    """One root's result."""

    visits: np.ndarray  # (a,) int32, by the root's legal actions, ascending
    value: float  # in -1..1 for the root's deciding player; NaN with one legal action, where nothing is searched


class Search(Protocol):
    def run(self, roots: Callable[[int, int], Game], rows: np.ndarray, evaluate: Evaluate, seed: int) -> list[Searched]:
        """Searches ``rows`` together, one leaf a root in each network call. ``roots(row, seed)`` deals a
        game from what the row's deciding player knows; it is asked once a row, and every simulation deals
        again from what that player knows in it."""
        ...
