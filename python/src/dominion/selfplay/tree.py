"""Way B's search in Rust (``python/rust/search.rs``; docs/design/selfplay-base.md, section 5)."""

from __future__ import annotations

from collections.abc import Callable
from typing import NamedTuple

import numpy as np

from dominion import Game
from dominion._core import ACTIONS, OBS_LEN, NativeSearch
from dominion.selfplay.search import Evaluate, SearchConfig, Searched

DEPTH = 200
"""The decisions one walk may pass before it takes the network's value where it stands."""


class Counts(NamedTuple):
    """What the walks of the last search met, summed over its roots. The times are of all threads."""

    simulations: int
    chosen: int  # actions chosen; divided by simulations, the mean depth
    nodes: int
    stopped: int  # walks stopped at the depth bound
    deal_ns: int
    step_ns: int
    row_ns: int


class Reach(NamedTuple):
    """How far the walks of one root went."""

    depth: int
    turns: int  # after the root's turn
    shuffled: bool  # the root's player shuffled
    ended: bool  # the game ended, by its rules or at the turn limit


class Tree:
    """A ``search.Search``. The root's noise is for training alone: give ``noise_share=0`` in ``config``
    elsewhere. The answer does not depend on ``threads``, nor a root's on the others searched with it."""

    def __init__(self, config: SearchConfig, *, threads: int = 8, depth: int = DEPTH):
        c = config
        self._native = NativeSearch(c.simulations, c.explore, c.blind, c.paired, c.noise_share, c.noise_total, depth, threads)
        self._obs = np.zeros((0, OBS_LEN), np.int16)
        self._mask = np.zeros((0, ACTIONS), np.bool_)

    def run(self, roots: Callable[[int, int], Game], rows: np.ndarray, evaluate: Evaluate, seed: int) -> list[Searched]:
        """As ``search.Search.run``. The arrays ``evaluate`` gets are overwritten after it returns. A
        root with one legal action gets all visits there and the value NaN, and is not evaluated."""
        games = [roots(int(r), seed) for r in rows]
        n = len(games)
        if len(self._obs) < n:
            self._obs, self._mask = np.zeros((n, OBS_LEN), np.int16), np.zeros((n, ACTIONS), np.bool_)
        obs, mask = self._obs[:n], self._mask[:n]
        self._native.start(games, np.ascontiguousarray(rows, np.uint64), seed)
        policy, value = np.zeros((0, 0), np.float32), np.zeros(0, np.float32)
        while m := self._native.walk(policy, value, obs, mask):
            answer = evaluate(obs[:m], mask[:m])
            policy, value = (np.ascontiguousarray(a, np.float32) for a in answer)
        return [Searched(*self._native.result(i)) for i in range(n)]

    def counts(self) -> Counts:
        return Counts(*self._native.counts())

    def reach(self, i: int) -> Reach:
        """Of the ``i``-th root of the last ``run``."""
        return Reach(*self._native.reach(i))
