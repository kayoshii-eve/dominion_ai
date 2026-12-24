"""The loop that plays many games side by side and records the learner's decisions: the
``Collector`` of ``selfplay.collect`` (docs/design/selfplay-base.md, section 3). NumPy only.

A game's number is ``row + rows * k`` for the ``k``-th game of its row, and everything drawn for it
(kingdom, deal, opponent, the learner's seat) comes from the collector's seed and that number, so a
game does not depend on the games beside it. A ``Starts`` is asked in the order rows fall free, which
does depend on them.
"""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any, NamedTuple

import numpy as np

from dominion import layout
from dominion._core import ACTIONS, OBS_LEN, Game
from dominion.batch import Batch, VecEnv
from dominion.selfplay.collect import TURN_CAP, Answer, Decisions, Opponents, Player, Start, Starts
from dominion.selfplay.explore import midway, turns_left
from dominion.selfplay.kingdoms import Split, split
from dominion.selfplay.tokens import SCENE_NUMBERS, tokenize

TURN_DECISIONS = 1000
"""Decisions of both seats within one turn at which a game is stopped, without a result."""

_BLOCK = 1 << 13
_POINTS = [SCENE_NUMBERS.index(name) for name in ("my_points", "other_points")]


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
        self.born = np.empty(_BLOCK, np.int64)  # the ``collect`` during which it was answered
        self.policy = np.empty((_BLOCK, width), np.float32)


class _Held:
    """The decisions of unfinished games as the engine wrote them, in slots of fixed blocks: a
    finished game's slots are used again."""

    def __init__(self) -> None:
        self.blocks: list[_Block] = []
        self.free: list[int] = []
        self.width = 0  # of the policy

    def put(self, obs: np.ndarray, mask: np.ndarray, answer: Answer, born: int | np.ndarray) -> list[int]:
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
        born = np.broadcast_to(born, n)
        for block, at, j in self._by_block(slots):
            block.obs[at] = obs[j]
            block.mask[at] = bits[j]
            block.column[at] = answer.column[j]
            block.value[at] = answer.value[j]
            block.born[at] = born[j]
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

    def answers(self, slots: list[int]) -> Answer:
        """What was answered in ``slots``, which stay held."""
        n = len(slots)
        out = Answer(np.empty(n, np.int64), np.empty((n, self.width), np.float32), np.empty(n, np.float32))
        for block, at, j in self._by_block(slots):
            for to, held in zip(out, (block.column, block.policy, block.value)):
                to[j] = held[at]
        return out

    def born(self, slots: list[int]) -> np.ndarray:
        out = np.empty(len(slots), np.int64)
        for block, at, j in self._by_block(slots):
            out[j] = block.born[at]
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
    chooses where games start; without it every game is on a training kingdom of ``kingdoms``, and
    new, but that the share ``backward`` of the rows plays ``explore.midway`` games, begun up to
    ``reach`` turns from the end.

    ``ages`` says of each decision of the last ``collect``, in its order, how many calls of ``collect``
    before that one it was answered: with an update after each, how many updates old it is.
    ``played`` holds the finished games of the last ``collect``, ``stopped`` every game this
    collector has stopped at ``turn_decisions``, and ``longest_turn`` the most decisions any turn has had.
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
        backward: float = 0.0,
    ):
        if opponents is None:
            opponents = Opponents(1.0, 0.0) if past is None else Opponents()
        if not np.isclose(opponents.self_play + opponents.past, 1) or min(opponents.self_play, opponents.past) < 0:
            raise ValueError(f"the shares of {opponents} are not shares that sum to 1")
        if past is None and opponents.past > 0:
            raise ValueError("a share of games against a past self needs one")
        if backward and starts is not None:
            raise ValueError("backward and starts both choose where games start")
        self.n, self.seed, self.past, self.opponents, self.starts = n, seed, past, opponents, starts
        self.kingdoms = split() if kingdoms is None else kingdoms
        self.turn_cap, self.turn_decisions, self.backward = turn_cap, turn_decisions, backward
        self.reach = 0
        self._reach = np.zeros(n, np.int64)  # as it was when the row's game began
        self.played: list[Played] = []
        self.stopped: list[Played] = []
        self.longest_turn = 0
        self.collects = 0  # calls of ``collect`` so far
        self.ages = np.empty(0, np.int64)
        # Every game is placed: the environment's own, of this one kingdom, are never asked about.
        self._env = VecEnv(n, seed, kingdom=self.kingdoms.train[:10], turn_limit=turn_cap)
        self._batch: Batch | None = None
        self._held = _Held()
        self._games: list[tuple[int, Start, Game, int, tuple[int, ...]]] = [()] * n  # filled by the first deal
        self._acts: list[list[int]] = [[] for _ in range(n)]
        self._slots: list[tuple[list[int], list[int]]] = [([], []) for _ in range(n)]
        self._k = np.zeros(n, np.int64)
        self._past_seat = np.full(n, -1, np.int8)
        self._turn = np.zeros(n, np.int64)
        self._last_turn = np.zeros(n, np.int64)  # a game that passes it is decided by its points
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
        self.collects += 1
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
            every = len(rows) == self.n  # then no copy: the rows are held before the environment steps
            obs, mask = (batch.obs, batch.mask) if every else (batch.obs[rows], batch.mask[rows])
            tokens = tokenize(obs, mask)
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
            for i, s, slot in zip(rows.tolist(), seat[rows].tolist(), self._held.put(obs, mask, answer, self.collects)):
                self._slots[i][s].append(slot)
        self._env.step(actions, out=batch)
        for acts, action in zip(self._acts, actions.tolist()):
            acts.append(action)

        self._in_turn += 1
        self.longest_turn = max(self.longest_turn, int(self._in_turn.max()))
        stop = ~batch.done & (self._in_turn >= self.turn_decisions)
        self._see_turn(batch)
        for i in np.flatnonzero(batch.done):
            self._finish(int(i), batch.outcome[i].tolist(), batch.score[i].tolist(), bool(batch.ended_limit[i]))
        over = ~batch.done & ~stop & (self._turn > self._last_turn)
        for i in np.flatnonzero(over):
            points = tokenize(batch.obs[[i]], batch.mask[[i]]).scene_numbers[0, _POINTS]
            mine, other = np.rint(10 * points).astype(int).tolist()
            score = [mine, other] if batch.seat[i] == 0 else [other, mine]
            ahead = int(np.sign(score[0] - score[1]))
            self._finish(int(i), [ahead, -ahead], score, True)
        for i in np.flatnonzero(stop):
            for slots in self._slots[i]:
                self._held.take(slots)
            self.stopped.append(self._leave(int(i), None, False))
        free = np.flatnonzero(batch.done | stop | over)
        if len(free):
            self._deal(free, batch)

    def _see_turn(self, batch: Batch) -> None:
        turn = layout.get(batch.obs, "turn_number").astype(np.int64)
        self._in_turn[turn != self._turn] = 0
        self._turn = turn

    def _finish(self, i: int, outcome: list[int], score: list[int], capped: bool) -> None:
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
        for i in rows.tolist():
            self._reach[i] = self.reach
            self._games[i] = self._new(i + self.n * int(self._k[i]), self.reach)
            self._k[i] += 1
            self._acts[i] = []
            self._slots[i] = ([], [])
        self._place(rows, batch)

    def _new(self, game: int, reach: int) -> tuple[int, Start, Game, int, tuple[int, ...]]:
        rng = np.random.default_rng([self.seed, game])
        if self.starts is None:
            start = Start(self.kingdoms.draw(rng))
        else:
            start = self.starts.next()
            k = tuple(sorted(start.kingdom))
            if not set(k) <= set(self.kingdoms.train) or k in self.kingdoms.new_sets:
                raise ValueError(f"a start on a kingdom kept out of training: {k}")
        setup, seed = (int(x) for x in rng.integers(2**63, size=2))
        if start.position is None and game % self.n < round(self.backward * self.n):
            distance = reach if rng.random() < 0.5 else int(rng.integers(reach + 1))
            start = Start(start.kingdom, str(distance), midway(rng, start.kingdom, setup, distance, self.turn_cap))
        position = start.position or Game(list(start.kingdom), setup, turn_limit=self.turn_cap)
        past = int(rng.integers(2)) if rng.random() < self.opponents.past else -1
        return game, start, position, seed, tuple(s for s in (0, 1) if s != past)

    def _place(self, rows: np.ndarray, batch: Batch) -> None:
        """Puts the games of ``rows`` where they start."""
        games = [self._games[i] for i in rows.tolist()]
        self._env.place(rows, [g[2] for g in games], [g[3] for g in games], batch)
        self._past_seat[rows] = [-1 if len(g[4]) == 2 else 1 - g[4][0] for g in games]
        self._turn[rows] = layout.get(batch.obs[rows], "turn_number")
        self._in_turn[rows] = 0
        begun = [g[1].situation if self.backward else None for g in games]
        left = [self.turn_cap if d is None else turns_left(int(d)) for d in begun]
        self._last_turn[rows] = np.minimum(self._turn[rows] + left - 1, self.turn_cap)

    def state(self) -> dict[str, Any]:
        """What a ``Collector`` made with the same arguments needs to go on where this one is, by
        ``restore``: the actions of every unfinished game and what the learner answered in it."""
        if self.starts is not None:
            raise ValueError("where the games of a Starts began is not kept")
        slots = [slot for seats in self._slots for one in seats for slot in one]
        return {
            "made": self._made(),
            "games": self._k.copy(),
            "acts": [np.array(acts, np.uint16) for acts in self._acts],
            "answered": np.array([[len(one) for one in seats] for seats in self._slots]),
            "answers": tuple(self._held.answers(slots)),
            "born": self._held.born(slots),
            "collects": self.collects,
            "longest_turn": self.longest_turn,
            "reach": (self.reach, self._reach.copy()),
        }

    def restore(self, state: dict[str, Any]) -> None:
        """Plays the unfinished games of ``state`` again, so the next ``collect`` returns what the
        other's would have."""
        if state["made"] != self._made() or self._batch is not None or self.starts is not None:
            raise ValueError(f"the state of {state['made']} needs a new collector made the same, not {self._made()}")
        self.longest_turn = state["longest_turn"]
        self.collects = state["collects"]
        self.reach, self._reach = state["reach"][0], state["reach"][1].copy()
        self._k = state["games"].copy()
        if not self._k.any():
            return
        self._games = [self._new(i + self.n * (int(k) - 1), int(self._reach[i])) for i, k in enumerate(self._k)]
        self._acts = [acts.tolist() for acts in state["acts"]]
        answers, born = Answer(*state["answers"]), state["born"]
        many = state["answered"]
        at = (np.cumsum(many) - many.ravel()).reshape(many.shape)  # of each seat's next answer
        lengths = np.array([len(acts) for acts in self._acts])
        steps = int(lengths.max())
        self._batch = batch = self._env.reset()
        for t in range(-steps, 1):  # each game starts so late that all reach their places together
            begin = np.flatnonzero(lengths == -t)
            if len(begin):
                self._place(begin, batch)
            if t == 0:
                break
            rows = np.flatnonzero(lengths >= -t)
            actions = batch.mask.argmax(1)  # a row whose game has not begun plays on unread
            actions[rows] = [self._acts[i][t] for i in rows.tolist()]
            seat = batch.seat.astype(np.intp)
            rows = rows[seat[rows] != self._past_seat[rows]]
            j = at[rows, seat[rows]]
            at[rows, seat[rows]] += 1
            if len(rows):
                slots = self._held.put(batch.obs[rows], batch.mask[rows], Answer(*(x[j] for x in answers)), born[j])
                for i, s, slot in zip(rows.tolist(), seat[rows].tolist(), slots):
                    self._slots[i][s].append(slot)
            self._env.step(actions, out=batch)
            self._in_turn += 1
            self._see_turn(batch)

    def _made(self) -> tuple:
        return self.n, self.seed, self.opponents, self.kingdoms, self.turn_cap, self.turn_decisions, self.backward

    def _record(self) -> Decisions:
        slots, *shared = zip(*self._ready)
        many = [len(x) for x in slots]
        every = [slot for x in slots for slot in x]
        self.ages = self.collects - self._held.born(every)
        obs, bits, column, value, policy = self._held.take(every)
        mask = np.unpackbits(bits, axis=1, count=ACTIONS).view(np.bool_)
        tokens = tokenize(obs, mask)
        kinds = (np.int64, np.uint8, np.float32, np.float32, np.bool_)
        game, seat, result, margin, capped = (np.repeat(np.array(x, t), many) for x, t in zip(shared, kinds))
        self._ready = []
        shares = policy[:, : tokens.action.shape[1]].copy()
        return Decisions(tokens, column, shares, value, game, seat, result, margin, capped)
