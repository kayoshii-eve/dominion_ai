"""The solitaire environment for PPO: ``dominion.solitaire`` with one goal as the task, handing
out the learner's decisions and, later, what followed each.

**Data shape.** Every decision handed out has an ``id``, counting from 0 in the order handed out.
``SolitaireEnv`` holds the decisions to answer now (``ids``, ``game``, ``obs``, ``mask``, all
aligned) and ``step`` takes one action per id and returns a ``Resolved``: flat arrays, one entry
per earlier decision whose outcome became known, with its reward, how its episode ended and the
id of the same game's next decision (``next``, -1 when the episode ended). Each id is resolved
exactly once. A loop keeps what it needs about a decision in flat arrays by id, and
``advantages`` follows ``next``. Rows of different games reach decisions at different times, so a
T x N array would hold empty cells (the idle seat's) and its rewards would be written back into
earlier cells; the flat form stores each observation once and names its successor.

**Rewards.** Write n_k for the learner's own turn (counted from 1) of its k-th decision of a
game. The episode's return is -T, T the own turn that reached the goal, or -C when it was not
reached. Decision k's reward is -(n_next - p_k): n_next is the turn of the next decision (of the
last decision of an episode, T or C), and p_k is n_k, except p_1 = 0. So the minus one of a new
turn goes to the last decision of the turn before (the one that passed the turn), and that of the
first turn to the first decision.

**Ends.** ``terminated``: the goal was reached. ``truncated``: it was not, because the game ran
past the learner's C-th own turn (the engine cuts it there, at turn number 2C) or ended by its
rules first (a goal 2 game that ends on three empty piles). Both count as -C and neither is
bootstrapped: the return is complete.

**How the last decision learns of the end.** Goal 3, and every truncation, arrives with the step
that ends the game, as does a Province goal reached by the answer that ends it. With the turn limit
that step may be an answer of the idle seat, after the learner's last decision. A Province goal
reached before the game is over shows in the Supply at the learner's next decision (in the same turn
if a buy is left, else after the idle seat has played), or arrives with the cut if no decision comes
before it; that resolves the decision that gained the Province, with T its own turn. The learner
never sees that next decision: the rest of the game is played by ``dominion.policies.BigMoney``,
because a ``VecEnv`` cannot reset one row. A goal reached on the learner's C-th turn counts, the cut
that follows notwithstanding: the return is -C and the episode reads terminated.

So a decision is unresolved while the idle seat plays: at most one per running game is carried
from one rollout into the next.

Which games are running depends on ``n``; game k of the seed stream has the same episode for
every ``n``, as long as an answer depends on its row alone. A kingdom with extra turns is refused:
the own turn is not exact there.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, fields

import numpy as np

from dominion.batch import VecEnv
from dominion.layout import FIELDS
from dominion.policies import BigMoney
from dominion.solitaire import PROVINCE_GOALS, Driver, _provinces_gained, own_turn_of

__all__ = ["GOALS", "Resolved", "SolitaireEnv", "advantages"]

GOALS = (1, 2, 3)
"""The goals of ``dominion.solitaire``: the 4th Province, the 8th Province, three empty piles."""

_EXTRA_TURN_CARDS = frozenset({"Outpost", "Possession"})
_TURN_NUMBER = FIELDS["turn_number"].offset


@dataclass
class Resolved:
    """The outcomes of earlier decisions, one entry per decision, in no particular order.
    ``next`` is the id of the same game's next decision, -1 when the episode ended here, which is
    when one of ``terminated`` and ``truncated`` is true."""

    id: np.ndarray  # int64
    game: np.ndarray  # int64
    reward: np.ndarray  # float32
    terminated: np.ndarray  # bool
    truncated: np.ndarray  # bool
    next: np.ndarray  # int64

    @classmethod
    def concat(cls, parts: Sequence[Resolved]) -> Resolved:
        """The entries of ``parts`` together, as one rollout."""
        dtypes = (np.int64, np.int64, np.float32, np.bool_, np.bool_, np.int64)
        return cls(
            *(
                np.concatenate([np.zeros(0, t), *(getattr(p, f.name) for p in parts)]).astype(t)
                for f, t in zip(fields(cls), dtypes, strict=True)
            )
        )


def _entries(ids, game, reward, terminated=False, truncated=False, following=-1) -> Resolved:
    n = len(ids)
    return Resolved(
        ids.astype(np.int64),
        game.astype(np.int64),
        reward.astype(np.float32),
        np.full(n, terminated),
        np.full(n, truncated),
        np.broadcast_to(np.asarray(following, np.int64), n),
    )


class SolitaireEnv:
    """``n`` games of ``kingdom`` side by side, the task being ``goal`` within ``limit`` (C) own
    turns. Between steps, ``ids``, ``game``, ``obs`` and ``mask`` are the decisions to answer:
    at least one, at most ``n``, each a copy and each the learner's. ``ruled`` counts the
    decisions answered by the fixed rule after a game's goal was reached."""

    def __init__(self, n: int, seed: int, kingdom: Sequence[str], goal: int, limit: int = 100):
        if goal not in GOALS:
            raise ValueError(f"goal must be one of {GOALS}, got {goal}")
        if limit < 1:
            raise ValueError(f"limit must be at least 1, got {limit}")
        if extra := sorted(_EXTRA_TURN_CARDS & set(kingdom)):
            raise ValueError(f"own turns are not counted with extra turns: {', '.join(extra)}")
        self.goal, self.limit = goal, limit
        self.ruled = 0
        self._driver = Driver(VecEnv(n, seed, kingdom=kingdom, turn_limit=2 * limit))
        self._finish = BigMoney(seed)
        self._row_game = np.full(n, -1, np.int64)
        self._over = np.zeros(n, np.bool_)  # the episode of the row's game has ended
        self._open = np.full(n, -1, np.int64)  # id of the row's unresolved decision
        self._turn = np.zeros(n, np.int64)  # its own turn, n_k
        self._from = np.zeros(n, np.int64)  # p_k
        self._count = 0
        self._run([])

    def step(self, actions: object) -> Resolved:
        """Answers ``ids[i]`` with ``actions[i]``, plays on to the next decisions of the learner
        and returns what was resolved meanwhile. An illegal action raises as ``VecEnv.step``
        does, and nothing moves."""
        actions = np.asarray(actions)
        if actions.shape != self.ids.shape or actions.dtype.kind not in "iu":
            raise ValueError(f"needs {len(self.ids)} integer actions, got {actions.dtype} {actions.shape}")
        parts: list[Resolved] = []
        self._drive(actions, parts)
        self._run(parts)
        return Resolved.concat(parts)

    def _run(self, parts: list[Resolved]) -> None:
        """Steps until the learner has a decision in a game whose episode goes on."""
        while not self._hand_out(parts):
            self._drive(np.zeros(0, np.int64), parts)

    def _hand_out(self, parts: list[Resolved]) -> bool:
        """Reads the driver's rows: ends the episodes whose Province goal shows, and takes the
        others as the decisions to answer, resolving the ones before them."""
        driver = self._driver
        rows, obs, mask, game = driver.rows, driver.obs, driver.mask, driver.game.astype(np.int64)
        new = self._row_game[rows] != game
        self._row_game[rows[new]] = game[new]
        self._over[rows[new]] = False
        self._open[rows[new]] = -1
        if self.goal != 3:
            met = ~self._over[rows] & (_provinces_gained(obs) >= PROVINCE_GOALS[self.goal - 1])
            r = rows[met]
            parts.append(_entries(self._open[r], game[met], self._from[r] - self._turn[r], terminated=True))
            self._over[r] = True
            self._open[r] = -1
        keep = ~self._over[rows]
        self._keep = keep
        if not keep.all():
            # What the rule answers on the next step, kept here to copy no row twice.
            self._ruled_rows = obs[~keep], mask[~keep]
            rows, obs, mask, game = rows[keep], obs[keep], mask[keep], game[keep]
        if not rows.size:
            return False
        self.obs, self.mask, self.game = obs, mask, game
        self.ids = np.arange(self._count, self._count + len(rows))
        self._count += len(rows)
        # The learner decides in its own turns only, and then either seat gives the same count.
        turn = own_turn_of(obs[:, _TURN_NUMBER], 0)
        seen = self._open[rows] >= 0
        r = rows[seen]
        parts.append(_entries(self._open[r], game[seen], self._from[r] - turn[seen], following=self.ids[seen]))
        self._open[rows] = self.ids
        self._turn[rows] = turn
        self._from[rows] = np.where(seen, turn, 0)
        return True

    def _drive(self, actions: np.ndarray, parts: list[Resolved]) -> None:
        """One step of the driver, ``actions`` answering the kept rows and the rule the rows of
        games whose episode has ended; then ends the episodes of the games that ended."""
        driver, keep = self._driver, self._keep
        answers = np.zeros(len(driver.rows), np.int64)
        answers[keep] = actions
        if not keep.all():
            answers[~keep] = self._finish(*self._ruled_rows)
        ended = driver.step(answers)
        self.ruled += int((~keep).sum())
        for e in ended:
            [row] = np.flatnonzero(self._row_game == e.game)
            if self._over[row]:
                continue
            reached = e.piles if self.goal == 3 else e.provinces.get(PROVINCE_GOALS[self.goal - 1])
            end = self.limit if reached is None else reached
            parts.append(
                _entries(
                    self._open[[row]],
                    np.array([e.game]),
                    self._from[[row]] - end,
                    terminated=reached is not None,
                    truncated=reached is None,
                )
            )
            self._over[row] = True
            self._open[row] = -1


def advantages(
    resolved: Resolved, values: object, gamma: float, lam: float, first_id: int = 0
) -> tuple[np.ndarray, np.ndarray]:
    """Generalised advantage estimates and lambda-returns of the decisions in ``resolved``, in its
    order. ``values[i - first_id]`` is the value of decision ``i`` and must cover every ``id`` and
    ``next`` of ``resolved``. A decision whose successor is in ``resolved`` continues into it; one
    whose successor is not (the rollout was cut there) bootstraps with the successor's value; one
    whose episode ended (``next`` -1) takes nothing after its reward."""
    values = np.asarray(values, np.float64)
    m = len(resolved.id)
    at = resolved.id - first_id
    ahead = resolved.next >= 0
    follow = resolved.next[ahead] - first_id
    for index in (at, follow):
        if index.size and not (0 <= index.min() and index.max() < len(values)):
            raise ValueError(f"values holds decisions {first_id} to {first_id + len(values) - 1} only")
    value = values[at]
    next_value = np.zeros(m)
    next_value[ahead] = values[follow]
    advantage = resolved.reward + gamma * next_value - value
    position = np.full(len(values), -1)
    position[at] = np.arange(m)
    link = np.full(m, -1)
    link[ahead] = position[follow]
    linked = link >= 0
    before = np.full(m, -1)
    before[link[linked]] = np.flatnonzero(linked)
    # Back along every game's chain at once, from its last entry here.
    frontier = np.flatnonzero(~linked)
    while frontier.size:
        previous = before[frontier]
        has = previous >= 0
        previous = previous[has]
        advantage[previous] += gamma * lam * advantage[frontier[has]]
        frontier = previous
    return advantage, advantage + value
