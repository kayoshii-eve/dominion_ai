"""The loop that plays many games side by side and records the learner's decisions: the
``Collector`` of ``selfplay.collect`` (docs/design/selfplay-base.md, section 3). NumPy only.

A game's number is ``row + rows * k`` for the ``k``-th game of its row, and everything drawn for it
(kingdom, deal, opponent, the learner's seat) comes from the collector's seed and that number, so a
game does not depend on the games beside it. A ``Starts`` is asked in the order rows fall free, which
does depend on them.
"""

from __future__ import annotations

from collections.abc import Iterator
from typing import NamedTuple, Protocol, runtime_checkable

import numpy as np

from dominion import layout
from dominion._core import ACTIONS, OBS_LEN, Game
from dominion.batch import Batch, VecEnv
from dominion.selfplay.collect import TURN_CAP, Answer, Decisions, Opponents, Player, Start, Starts
from dominion.selfplay.kingdoms import Split, split
from dominion.selfplay.tokens import tokenize

TURN_DECISIONS = 1000
"""Decisions of both seats within one turn at which a game is stopped, without a result."""

_BLOCK = 1 << 13


@runtime_checkable
class Remembers(Protocol):
    """A ``Player`` that carries something from one decision of a game to the next."""

    def forget(self, rows: np.ndarray, seats: np.ndarray) -> None:
        """The next decision of seat ``seats[j]`` in row ``rows[j]`` is its first of a new game."""
        ...


class Played(NamedTuple):
    """A game that left its row: ``position`` dealt again from ``seed``, then ``acts``."""

    game: int
    start: Start
    position: Game  # ``start.position``, or the new game of ``start.kingdom``
    seed: int
    acts: np.ndarray  # (t,) uint16, the actions of both seats
    seats: tuple[int, ...]  # the learner's
    score: tuple[int, int] | None  # None: stopped at ``turn_decisions``, no result
    capped: bool

    def replay(self) -> Game:
        """The game where it left the row."""
        game = self.position.determinize(self.position.decision[0], self.seed)
        for action in self.acts:
            game.step(int(action))
        return game


class _Block:
    def __init__(self, width: int):
        self.obs = np.empty((_BLOCK, OBS_LEN), np.int16)
        self.mask = np.empty((_BLOCK, (ACTIONS + 7) // 8), np.uint8)
        self.column = np.empty(_BLOCK, np.int64)
        self.value = np.empty(_BLOCK, np.float32)
        self.policy = np.empty((_BLOCK, width), np.float32)


class _Held:
    """The decisions of unfinished games as the engine wrote them, in slots of fixed blocks: a
    finished game's slots are used again."""

    def __init__(self) -> None:
        self.blocks: list[_Block] = []
        self.free: list[int] = []
        self.width = 0  # of the policy

    def put(self, obs: np.ndarray, mask: np.ndarray, answer: Answer) -> list[int]:
        n, a = answer.policy.shape
        if a > self.width:
            self.width = a
            for block in self.blocks:
                block.policy = np.pad(block.policy, ((0, 0), (0, a - block.policy.shape[1])))
        while len(self.free) < n:
            first = len(self.blocks) * _BLOCK
            self.free.extend(range(first + _BLOCK - 1, first - 1, -1))
            self.blocks.append(_Block(self.width))
        slots = self.free[-n:]
        del self.free[-n:]
        bits = np.packbits(mask, axis=1)
        for block, at, j in self._by_block(slots):
            block.obs[at] = obs[j]
            block.mask[at] = bits[j]
            block.column[at] = answer.column[j]
            block.value[at] = answer.value[j]
            block.policy[at] = 0
            block.policy[at, :a] = answer.policy[j]
        return slots

    def take(self, slots: list[int]) -> tuple[np.ndarray, ...]:
        """``obs``, packed mask, column, value and policy of ``slots``, which become free."""
        n = len(slots)
        out = (
            np.empty((n, OBS_LEN), np.int16),
            np.empty((n, (ACTIONS + 7) // 8), np.uint8),
            np.empty(n, np.int64),
            np.empty(n, np.float32),
            np.empty((n, self.width), np.float32),
        )
        for block, at, j in self._by_block(slots):
            for to, held in zip(out, (block.obs, block.mask, block.column, block.value, block.policy)):
                to[j] = held[at]
        self.free.extend(slots)
        return out

    def _by_block(self, slots: list[int]) -> Iterator[tuple[_Block, np.ndarray, np.ndarray]]:
        number, at = np.divmod(np.array(slots, np.intp), _BLOCK)
        for b in np.unique(number):
            j = np.flatnonzero(number == b)
            yield self.blocks[b], at[j], j


class Collector:
    """``n`` games side by side (``collect.Collector``).

    Each game is against the learner itself or against ``past``, in the shares of ``opponents``
    (with no ``past``: all against itself). The decisions of ``past`` are not recorded. ``starts``
    chooses where games start; without it every game is new, on a training kingdom of ``kingdoms``.
    A player with ``forget`` (``Remembers``) is told which decisions are a seat's first of a game; in
    the record that is the first row of each ``(game, seat)``.

    ``played`` holds the finished games of the last ``collect``, ``stopped`` every game ever stopped
    at ``turn_decisions``, and ``longest_turn`` the most decisions any turn has had.
    """

    def __init__(
        self,
        n: int,
        seed: int,
        past: Player | None = None,
        opponents: Opponents | None = None,
        starts: Starts | None = None,
        kingdoms: Split | None = None,
        turn_cap: int = TURN_CAP,
        turn_decisions: int = TURN_DECISIONS,
    ):
        if opponents is None:
            opponents = Opponents(1.0, 0.0) if past is None else Opponents()
        if not np.isclose(opponents.self_play + opponents.past, 1) or min(opponents.self_play, opponents.past) < 0:
            raise ValueError(f"the shares of {opponents} are not shares that sum to 1")
        if past is None and opponents.past > 0:
            raise ValueError("a share of games against a past self needs one")
        self.n, self.seed, self.past, self.opponents, self.starts = n, seed, past, opponents, starts
        self.kingdoms = split() if kingdoms is None else kingdoms
        self.turn_cap, self.turn_decisions = turn_cap, turn_decisions
        self.played: list[Played] = []
        self.stopped: list[Played] = []
        self.longest_turn = 0
        # Every game is placed: the environment's own, of this one kingdom, are never asked about.
        self._env = VecEnv(n, seed, kingdom=self.kingdoms.train[:10], turn_limit=turn_cap)
        self._batch: Batch | None = None
        self._held = _Held()
        self._games: list[tuple[int, Start, Game, int, tuple[int, ...]]] = [()] * n  # filled by the first deal
        self._acts: list[list[int]] = [[] for _ in range(n)]
        self._slots: list[tuple[list[int], list[int]]] = [([], []) for _ in range(n)]
        self._k = np.zeros(n, np.int64)
        self._past_seat = np.full(n, -1, np.int8)
        self._asked = np.zeros((n, 2), np.bool_)
        self._turn = np.zeros(n, np.int64)
        self._in_turn = np.zeros(n, np.int64)
        # Finished and not yet returned: slots, then what their rows share: game, seat, result, margin, capped.
        self._ready: list[tuple[list[int], int, int, int, int, bool]] = []

    def collect(self, player: Player, decisions: int) -> Decisions:
        if decisions < 1:
            raise ValueError(f"decisions must be at least 1, got {decisions}")
        if self._batch is None:
            batch = self._env.reset()
            self._deal(np.arange(self.n), batch)
            self._batch = batch
        self.played = []
        while sum(len(ready[0]) for ready in self._ready) < decisions:
            self._step(player)
        return self._record()

    def _step(self, player: Player) -> None:
        batch = self._batch
        seat = batch.seat.astype(np.intp)
        theirs = seat == self._past_seat
        actions = np.zeros(self.n, np.int64)
        kept = None
        for who, rows in ((player, np.flatnonzero(~theirs)), (self.past, np.flatnonzero(theirs))):
            if not len(rows):
                continue
            first = rows[~self._asked[rows, seat[rows]]]
            if len(first) and isinstance(who, Remembers):
                who.forget(first, seat[first])
            self._asked[first, seat[first]] = True
            every = len(rows) == self.n  # then no copy: the rows are held before the environment steps
            obs, mask = (batch.obs, batch.mask) if every else (batch.obs[rows], batch.mask[rows])
            tokens = tokenize(obs, mask, self.turn_cap)
            answer = who.answer(tokens, rows, self._env)
            legal = (tokens.action >= 0).sum(1)
            if ((answer.column < 0) | (answer.column >= legal)).any():
                raise ValueError("a player answered a column that holds no legal action")
            actions[rows] = tokens.action[np.arange(len(rows)), answer.column]
            if not theirs[rows[0]]:
                kept = (rows, obs, mask, answer)
        # Held only once every player has answered, so a player that raises leaves no decision twice.
        if kept is not None:
            rows, obs, mask, answer = kept
            for i, s, slot in zip(rows.tolist(), seat[rows].tolist(), self._held.put(obs, mask, answer)):
                self._slots[i][s].append(slot)
        self._env.step(actions, out=batch)
        for acts, action in zip(self._acts, actions.tolist()):
            acts.append(action)

        self._in_turn += 1
        self.longest_turn = max(self.longest_turn, int(self._in_turn.max()))
        stop = ~batch.done & (self._in_turn >= self.turn_decisions)
        turn = layout.get(batch.obs, "turn_number").astype(np.int64)
        self._in_turn[turn != self._turn] = 0
        self._turn = turn
        for i in np.flatnonzero(batch.done):
            self._finish(int(i), batch)
        for i in np.flatnonzero(stop):
            for slots in self._slots[i]:
                self._held.take(slots)
            self.stopped.append(self._leave(int(i), None, False))
        free = np.flatnonzero(batch.done | stop)
        if len(free):
            self._deal(free, batch)

    def _finish(self, i: int, batch: Batch) -> None:
        outcome, score = batch.outcome[i].tolist(), batch.score[i].tolist()
        capped = bool(batch.ended_limit[i])
        game, start = self._games[i][:2]
        for s, slots in enumerate(self._slots[i]):
            if slots:
                self._ready.append((slots, game, s, outcome[s], score[s] - score[1 - s], capped))
        if self.starts is not None:
            self.starts.ended(start, outcome)
        self.played.append(self._leave(i, (score[0], score[1]), capped))

    def _leave(self, i: int, score: tuple[int, int] | None, capped: bool) -> Played:
        game, start, position, seed, seats = self._games[i]
        return Played(game, start, position, seed, np.array(self._acts[i], np.uint16), seats, score, capped)

    def _deal(self, rows: np.ndarray, batch: Batch) -> None:
        """A new game in each of ``rows``."""
        positions, seeds = [], []
        for i in rows.tolist():
            game = i + self.n * int(self._k[i])
            self._k[i] += 1
            rng = np.random.default_rng([self.seed, game])
            if self.starts is None:
                start = Start(self.kingdoms.draw(rng))
            else:
                start = self.starts.next()
                k = tuple(sorted(start.kingdom))
                if not set(k) <= set(self.kingdoms.train) or k in self.kingdoms.new_sets:
                    raise ValueError(f"a start on a kingdom kept out of training: {k}")
            setup, seed = (int(x) for x in rng.integers(2**63, size=2))
            position = start.position or Game(list(start.kingdom), setup, turn_limit=self.turn_cap)
            past = int(rng.integers(2)) if rng.random() < self.opponents.past else -1
            self._past_seat[i] = past
            self._games[i] = (game, start, position, seed, tuple(s for s in (0, 1) if s != past))
            self._acts[i] = []
            self._slots[i] = ([], [])
            positions.append(position)
            seeds.append(seed)
        self._env.place(rows, positions, seeds, batch)
        self._asked[rows] = False
        self._turn[rows] = layout.get(batch.obs[rows], "turn_number")
        self._in_turn[rows] = 0

    def _record(self) -> Decisions:
        slots, *shared = zip(*self._ready)
        many = [len(x) for x in slots]
        obs, bits, column, value, policy = self._held.take([slot for x in slots for slot in x])
        mask = np.unpackbits(bits, axis=1, count=ACTIONS).view(np.bool_)
        tokens = tokenize(obs, mask, self.turn_cap)
        kinds = (np.int64, np.uint8, np.float32, np.float32, np.bool_)
        game, seat, result, margin, capped = (np.repeat(np.array(x, t), many) for x, t in zip(shared, kinds))
        self._ready = []
        shares = policy[:, : tokens.action.shape[1]].copy()
        return Decisions(tokens, column, shares, value, game, seat, result, margin, capped)
