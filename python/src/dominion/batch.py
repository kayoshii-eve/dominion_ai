"""The batch environment: many games stepped per call, one row per game."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, fields

import numpy as np

from dominion._core import ACTIONS, OBS_LEN, Game, NativeVecEnv


@dataclass
class Batch:
    """One row per game, after ``reset`` or ``step``.

    ``obs`` and ``mask`` are the deciding player's observation and legal entries: the only
    arrays a policy should receive. ``score`` and ``outcome`` are by seat (seat 0 took the first
    turn) and describe the game that ended in the row; they are 0 where ``done`` is false.
    """

    obs: np.ndarray  # (n, OBS_LEN) int16
    mask: np.ndarray  # (n, ACTIONS) bool
    seat: np.ndarray  # (n,) uint8, the deciding player
    seat_a: np.ndarray  # (n,) uint8, the seat agent A takes in this game
    game: np.ndarray  # (n,) uint64, the game's number in the run's seed stream
    done: np.ndarray  # (n,) bool, the step ended this row's game; a new game is shown
    score: np.ndarray  # (n, 2) int16, final points by seat of the game that ended
    outcome: np.ndarray  # (n, 2) int8, 1 win, 0 tie, -1 loss by seat of the game that ended
    ended_game: np.ndarray  # (n,) uint64, the number of the game that ended
    ended_seat_a: np.ndarray  # (n,) uint8, the seat agent A took in the game that ended

    @staticmethod
    def empty(n: int) -> Batch:
        return Batch(
            obs=np.zeros((n, OBS_LEN), np.int16),
            mask=np.zeros((n, ACTIONS), np.bool_),
            seat=np.zeros(n, np.uint8),
            seat_a=np.zeros(n, np.uint8),
            game=np.zeros(n, np.uint64),
            done=np.zeros(n, np.bool_),
            score=np.zeros((n, 2), np.int16),
            outcome=np.zeros((n, 2), np.int8),
            ended_game=np.zeros(n, np.uint64),
            ended_seat_a=np.zeros(n, np.uint8),
        )

    def arrays(self) -> list[np.ndarray]:
        return [getattr(self, f.name) for f in fields(self)]

    @property
    def agent(self) -> np.ndarray:
        """Which agent answers each row: 0 for A, 1 for B."""
        return (self.seat != self.seat_a).astype(np.uint8)


def _check_out(out: Batch, n: int) -> None:
    want = Batch.empty(0)
    for f in fields(Batch):
        got, model = getattr(out, f.name), getattr(want, f.name)
        if not isinstance(got, np.ndarray) or got.dtype != model.dtype:
            raise TypeError(f"out.{f.name} must be a numpy array of {model.dtype}")
        if got.shape != (n, *model.shape[1:]):
            raise ValueError(f"out.{f.name} has shape {got.shape}, needs {(n, *model.shape[1:])}")
        if not got.flags.c_contiguous:
            raise ValueError(f"out.{f.name} must be C-contiguous")


def _actions(actions: object, n: int) -> np.ndarray:
    a = np.asarray(actions)
    if a.dtype.kind not in "iu":
        raise TypeError(f"actions must be integers, got {a.dtype}")
    if a.shape != (n,):
        raise ValueError(f"actions has shape {a.shape}, needs ({n},)")
    if n and (a.min() < 0 or a.max() >= ACTIONS):
        raise ValueError(f"actions must be in 0..{ACTIONS}")
    return np.ascontiguousarray(a, dtype=np.uint16)


class VecEnv:
    """``n`` games stepped together.

    ``kingdom`` names ten kingdom cards for every game; ``None`` draws ten at random per game
    from ``dominion.kingdom_cards()``. With ``auto_single`` the engine answers a decision with
    one legal choice itself, except the first decision of a turn after a turn that returned
    none (rule A1), which still comes back with one legal choice.

    ``reset`` and ``step`` return a fresh ``Batch`` unless ``out`` is given, in which case they
    write into ``out`` (no allocation) and return it. The engine writes straight into the
    arrays with the GIL released; only ``actions`` of another integer type is copied to uint16.
    """

    def __init__(self, n: int, seed: int, kingdom: Sequence[str] | None = None, auto_single: bool = True):
        self._env = NativeVecEnv(n, seed, list(kingdom) if kingdom is not None else None, auto_single)
        self.n = n
        self.seed = seed

    def reset(self, out: Batch | None = None) -> Batch:
        out = self._out(out)
        self._env.reset(*out.arrays())
        return out

    def step(self, actions: object, out: Batch | None = None) -> Batch:
        """Answers row ``i`` with ``actions[i]``. Raises ``IllegalActionError`` naming the row and
        game, ``ValueError`` or ``TypeError`` for a wrong shape or dtype; nothing moves then."""
        a = _actions(actions, self.n)
        out = self._out(out)
        self._env.step(a, *out.arrays())
        return out

    def game(self, i: int, seed: int) -> Game:
        """A handle on a copy of row ``i``'s game with its own chance source from ``seed``."""
        return self._env.game(i, seed)

    def debug_true_state(self, i: int) -> str:
        """Row ``i``'s true state, hidden cards included. For a developer, never a policy."""
        return self._env.debug_true_state(i)

    def timing(self) -> dict[str, int]:
        keys = ("steps", "rows_written", "games_started", "engine_ns", "start_ns", "write_ns")
        return dict(zip(keys, self._env.timing(), strict=True))

    def _out(self, out: Batch | None) -> Batch:
        if out is None:
            return Batch.empty(self.n)
        _check_out(out, self.n)
        return out
