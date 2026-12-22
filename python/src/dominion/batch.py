"""The batch environment: many games stepped per call, one row per game."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, fields

import numpy as np

from dominion._core import ACTIONS, DEFAULT_TURN_LIMIT, KINDS, OBS_LEN, Game, IllegalActionError, NativeVecEnv


@dataclass
class Batch:
    """One row per game, after ``reset`` or ``step``.

    ``obs`` and ``mask`` are the deciding player's observation and legal entries: the only
    arrays a policy should receive. ``score`` and ``outcome`` are by seat (seat 0 took the first
    turn) and describe the game that ended in the row; they are 0 where ``done`` is false.
    ``agent_score`` and ``agent_outcome`` give the same by agent (column 0 is agent A).

    A game whose turn number passed the environment's ``turn_limit`` ends there: its row is
    ``done`` with ``ended_limit`` true, and its ``score`` and ``outcome`` are 0. That 0 means
    "no result", not a tie and not zero points: the engine gives no public reader of the points
    of a game in progress, so such a game was not scored. Never sum, average or compare the
    ``score`` or ``outcome`` of a row with ``ended_limit`` true; select ``done & ~ended_limit``
    first.

    The last position of a game is never returned. Its final Supply, which both players see, is
    in ``ended_card`` and ``ended_supply`` of the row, by the card slots of the game that ended,
    not of the game the row now shows: ``ended_card`` is its rows' ``card`` field and
    ``ended_supply`` the cards of each left in the Supply; a kind that never had a pile there is
    0, as an empty pile is. ``ended_trash`` is the cards of each in the trash, which both players
    see too. All three are given at the turn limit as well.
    Where ``done`` is false they are -1, 0 and 0.

    The arrays belong to the call that wrote them. A call given ``out=batch`` overwrites them in
    place, so copy what you keep (``batch.obs.copy()``) before the next call.
    """

    obs: np.ndarray  # (n, OBS_LEN) int16
    mask: np.ndarray  # (n, ACTIONS) bool
    seat: np.ndarray  # (n,) uint8, the deciding player
    seat_a: np.ndarray  # (n,) uint8, the seat agent A takes in this game
    game: np.ndarray  # (n,) uint64, the game's number in the run's seed stream
    done: np.ndarray  # (n,) bool, the step ended this row's game; a new game is shown
    score: np.ndarray  # (n, 2) int16, final points by seat of the game that ended; 0 and no result if ended_limit
    outcome: np.ndarray  # (n, 2) int8, 1 win, 0 tie, -1 loss by seat; 0 and no result if ended_limit
    ended_game: np.ndarray  # (n,) uint64, the number of the game that ended
    ended_seat_a: np.ndarray  # (n,) uint8, the seat agent A took in the game that ended
    ended_limit: np.ndarray  # (n,) bool, the game that ended passed the turn limit: score and outcome are no result
    ended_card: np.ndarray  # (n, KINDS) int16, the card numbers of the game that ended; -1 for no card
    ended_supply: np.ndarray  # (n, KINDS) int16, cards left in its Supply, by the slots of ended_card
    ended_trash: np.ndarray  # (n, KINDS) int16, cards in its trash, by the slots of ended_card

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
            ended_limit=np.zeros(n, np.bool_),
            ended_card=np.full((n, KINDS), -1, np.int16),
            ended_supply=np.zeros((n, KINDS), np.int16),
            ended_trash=np.zeros((n, KINDS), np.int16),
        )

    def arrays(self) -> list[np.ndarray]:
        return [getattr(self, f.name) for f in fields(self)]

    @property
    def agent(self) -> np.ndarray:
        """Which agent answers each row: 0 for A, 1 for B."""
        return (self.seat != self.seat_a).astype(np.uint8)

    def _by_agent(self, by_seat: np.ndarray) -> np.ndarray:
        seat_a = self.ended_seat_a.astype(np.intp)
        rows = np.arange(len(seat_a))
        return np.stack([by_seat[rows, seat_a], by_seat[rows, 1 - seat_a]], axis=1)

    @property
    def agent_outcome(self) -> np.ndarray:
        """(n, 2) int8: the outcome of the game that ended in each row, column 0 for agent A and
        column 1 for agent B. 0 where ``done`` is false, and 0 where ``ended_limit`` is true,
        where it means no result and not a tie."""
        return self._by_agent(self.outcome)

    @property
    def agent_score(self) -> np.ndarray:
        """(n, 2) int16: the final points of the game that ended in each row by agent, as
        ``agent_outcome``: 0 where ``done`` is false, and 0 meaning no result where
        ``ended_limit`` is true."""
        return self._by_agent(self.score)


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
    """A private ``uint16`` copy of the caller's answers, checked after it is copied: the check
    and the step read the same values whatever another thread writes to the caller's array."""
    a = np.array(actions)
    if a.dtype.kind not in "iu":
        raise TypeError(f"actions must be integers, got {a.dtype}")
    if a.shape != (n,):
        raise ValueError(f"actions has shape {a.shape}, needs ({n},)")
    if n and (a.min() < 0 or a.max() >= ACTIONS):
        row = int(np.flatnonzero((a < 0) | (a >= ACTIONS))[0])
        raise IllegalActionError(f"row {row}: action {int(a[row])} is outside 0..{ACTIONS}")
    return np.ascontiguousarray(a, dtype=np.uint16)


class VecEnv:
    """``n`` games stepped together, one row per game.

    ``kingdom`` names ten kingdom cards for every game; ``None`` draws ten at random per game
    from ``dominion.kingdom_cards()``. ``landscapes`` names the Events and Ways of a named
    kingdom ("Inheritance", "Way of the Mouse"), and ``mouse`` the kingdom card Way of the Mouse
    sets aside. ``traits`` maps each Trait to the kingdom pile it is on (``{"Cheap": "Village"}``).
    A kingdom or a game the engine refuses raises ``ValueError`` with the engine's message when
    the environment is built. Random kingdoms have no landscape. With ``auto_single`` the engine answers a decision with
    one legal choice itself, except the first decision of a turn after a turn that returned
    none (rule A1), which still comes back with one legal choice. A game whose turn number
    passes ``turn_limit`` (1 to ``dominion.MAX_TURN_LIMIT``) after a step ends there, marked
    ``ended_limit``, so every game ends however the agents play.

    ``reset`` and ``step`` return a fresh ``Batch`` unless ``out`` is given, in which case they
    write into ``out`` (no allocation), overwriting what the previous call wrote there, and
    return it. The engine writes straight into the arrays with the GIL released. ``step`` copies
    ``actions`` in each layer, once here and once in the native call, and checks and applies the
    copy.

    Threads: use one environment from one thread. The arrays passed to a call (``actions`` and
    every array of ``out``) must not be written by another thread until the call returns, and
    writing them is outside what the package supports (a second writer is a data race in Rust's
    memory model). In the tests, a thread writing them during a step caused no crash and no
    inconsistent game that was observed: the step works from its copy of ``actions`` and from its
    own record of the legal answers. Nothing is promised: the content of ``out`` after such a
    call is not guaranteed, nor which of the two writers' values a read in the middle of the call
    sees.

    A ``done`` row already shows the first decision of the next game; the last position of the
    game that ended is never returned, only its results and its final Supply (``Batch``).
    ``debug_true_game`` and ``debug_true_state`` hold the
    true state, hidden cards and all: never give them, or a handle built from them, to a policy.
    A search starts from ``sample_game``.
    """

    def __init__(
        self,
        n: int,
        seed: int,
        kingdom: Sequence[str] | None = None,
        auto_single: bool = True,
        turn_limit: int = DEFAULT_TURN_LIMIT,
        *,
        landscapes: Sequence[str] = (),
        mouse: str | None = None,
        traits: dict[str, str] | None = None,
    ):
        self._env = NativeVecEnv(
            n,
            seed,
            list(kingdom) if kingdom is not None else None,
            auto_single,
            turn_limit,
            list(landscapes),
            mouse,
            traits,
        )
        self.seed = seed

    @property
    def n(self) -> int:
        """The number of games, one per row."""
        return self._env.n

    @property
    def turn_limit(self) -> int:
        """The turn limit the engine applies, read from the native environment."""
        return self._env.turn_limit

    def reset(self, out: Batch | None = None) -> Batch:
        """Starts games 0 to n - 1 of the seed stream and returns their first decisions. Every
        call starts the same games again: a second ``reset`` (or a second ``dominion.play``,
        which calls it) replays them. With ``out`` it clears every array of ``out``, ``done``,
        ``ended_limit``, ``score`` and ``outcome`` included. Raises ``ValueError`` when a game
        cannot be set up; the games that ran before the call then stay."""
        out = self._out(out)
        self._env.reset(*out.arrays())
        return out

    def step(self, actions: object, out: Batch | None = None) -> Batch:
        """Answers row ``i`` with ``actions[i]`` and returns every row's next decision. Raises
        ``IllegalActionError`` for an action the decision does not offer (naming the row and game)
        and for one outside ``0..ACTIONS`` (naming the row), ``ValueError`` or ``TypeError`` for a
        wrong shape or dtype, ``RuntimeError`` before ``reset``; nothing moves then. A
        ``ValueError`` for a game that cannot be set up comes after games moved: the environment
        then holds no games and raises ``RuntimeError`` until ``reset``."""
        a = _actions(actions, self.n)
        out = self._out(out)
        self._env.step(a, *out.arrays())
        return out

    def sample_game(self, i: int, seed: int) -> Game:
        """A handle on a game dealt at random from what the deciding player of row ``i`` knows,
        with its own chance source from ``seed``: where a search for that player starts. Its
        observation for that player equals the row. Raises ``RuntimeError`` before ``reset``,
        ``ValueError`` for a row outside ``0..n``."""
        return self._env.sample_game(i, seed)

    def debug_true_game(self, i: int, seed: int) -> Game:
        """A handle on a copy of row ``i``'s game holding its true state, hidden cards and all,
        with its own chance source from ``seed``. For a developer or a referee, never a policy
        or a search: ``observe`` on it reads either player's cards. Raises as ``sample_game``."""
        return self._env.debug_true_game(i, seed)

    def debug_true_state(self, i: int) -> str:
        """Row ``i``'s true state as text, hidden cards included. For a developer, never a
        policy. Raises as ``sample_game``."""
        return self._env.debug_true_state(i)

    def timing(self) -> dict[str, int]:
        keys = ("steps", "rows_written", "games_started", "engine_ns", "start_ns", "write_ns")
        return dict(zip(keys, self._env.timing(), strict=True))

    def _out(self, out: Batch | None) -> Batch:
        if out is None:
            return Batch.empty(self.n)
        _check_out(out, self.n)
        return out
