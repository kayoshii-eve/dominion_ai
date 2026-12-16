"""Two agents over one batch: agent A answers the rows of its seat, agent B the others.

Each game seats agent A from the run's seed (``Batch.seat_a``), alternating from one game
number to the next, so A goes first in every other game without the caller doing anything.
A policy is a callable ``policy(obs, mask) -> actions`` over the rows it answers.

Which rows a policy gets changes from call to call: position ``j`` of its arguments is a
different game from one call to the next. A policy with memory keys it by game number
(``batch.game``), which ``act(..., with_ids=True)`` passes, or splits the batch itself with
``split`` and ``join``.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np

from dominion.batch import Batch, VecEnv

Policy = Callable[..., np.ndarray]


def split(batch: Batch) -> tuple[np.ndarray, np.ndarray]:
    """The row indices agent A answers and those agent B answers."""
    a = batch.seat == batch.seat_a
    return np.flatnonzero(a), np.flatnonzero(~a)


def join(n: int, rows_a: np.ndarray, actions_a: np.ndarray, rows_b: np.ndarray, actions_b: np.ndarray) -> np.ndarray:
    """One action per row from the two agents' answers. Every row must be answered once, with
    an integer: ``TypeError`` for any other dtype, ``ValueError`` for a row missing or twice."""
    out = np.zeros(n, np.int64)
    seen = np.zeros(n, np.int64)
    for rows, actions in ((rows_a, actions_a), (rows_b, actions_b)):
        actions = np.asarray(actions)
        if actions.size and actions.dtype.kind not in "iu":
            raise TypeError(f"answers must be integers, got {actions.dtype}")
        if actions.shape != rows.shape:
            raise ValueError(f"{rows.shape[0]} rows answered with {actions.shape} actions")
        out[rows] = actions
        np.add.at(seen, rows, 1)
    if not (seen == 1).all():
        raise ValueError("every row must be answered by exactly one agent")
    return out


def act(batch: Batch, policy_a: Policy, policy_b: Policy, *, with_ids: bool = False) -> np.ndarray:
    """Asks each agent about its rows only and joins the answers. Each policy receives copies of
    its rows' ``obs`` and ``mask`` and nothing else; with ``with_ids`` it is called
    ``policy(obs, mask, rows, games)``, where ``rows`` are the row indices it answers and
    ``games`` their game numbers, the key for anything it remembers about a game."""
    rows_a, rows_b = split(batch)
    answers = []
    for rows, policy in ((rows_a, policy_a), (rows_b, policy_b)):
        if not len(rows):
            answers.append(np.zeros(0, np.int64))
        elif with_ids:
            answers.append(policy(batch.obs[rows], batch.mask[rows], rows, batch.game[rows]))
        else:
            answers.append(policy(batch.obs[rows], batch.mask[rows]))
    return join(len(batch.seat), rows_a, answers[0], rows_b, answers[1])


@dataclass
class Tally:
    """Results of complete games for agents A and B. A game ended at the turn limit counts in
    ``games``, ``first`` and ``limited``, and in no win, tie or points: it has no result, and its
    zeros in ``Batch.score`` and ``Batch.outcome`` are not a tie. ``wins``, ``ties``,
    ``points``, ``scored_first``, ``wins_first`` and the rates of ``table`` are over the
    ``scored`` games only; ``first`` counts every game."""

    games: int = 0
    limited: int = 0
    wins: list[int] = field(default_factory=lambda: [0, 0])
    ties: int = 0
    first: list[int] = field(default_factory=lambda: [0, 0])
    scored_first: list[int] = field(default_factory=lambda: [0, 0])
    wins_first: list[int] = field(default_factory=lambda: [0, 0])
    points: list[int] = field(default_factory=lambda: [0, 0])

    @property
    def scored(self) -> int:
        """The games that ended by the rules of the game, with a result."""
        return self.games - self.limited

    def add(self, score: np.ndarray, outcome: np.ndarray, seat_a: int, *, limited: bool) -> None:
        """Counts one ended game. ``limited`` is ``Batch.ended_limit`` of its row and has no
        default, so a caller cannot leave it out; when it is true ``score`` and ``outcome`` are
        not read."""
        seats = (seat_a, 1 - seat_a)
        self.games += 1
        self.first[seats.index(0)] += 1
        if limited:
            self.limited += 1
            return
        self.scored_first[seats.index(0)] += 1
        for agent, seat in enumerate(seats):
            self.points[agent] += int(score[seat])
            if outcome[seat] == 1:
                self.wins[agent] += 1
                self.wins_first[agent] += seat == 0
        self.ties += int(outcome[0] == 0)

    def table(self, names: tuple[str, str] = ("A", "B")) -> str:
        """The result table. ``win rate`` and ``mean points`` divide by the scored games and show
        ``-`` when there are none; every other row counts scored games too, and games ended at the
        turn limit show only in the header and in their own row."""
        scored = self.scored

        def per_scored(value: float, digits: int) -> str:
            return f"{value / scored:.{digits}f}" if scored else "-"

        rows = [
            ("agent", names[0], names[1]),
            ("wins", self.wins[0], self.wins[1]),
            ("ties", self.ties, self.ties),
            ("losses", self.wins[1], self.wins[0]),
            ("win rate", per_scored(self.wins[0], 4), per_scored(self.wins[1], 4)),
            ("scored games going first", self.scored_first[0], self.scored_first[1]),
            ("wins going first", self.wins_first[0], self.wins_first[1]),
            ("wins going second", self.wins[0] - self.wins_first[0], self.wins[1] - self.wins_first[1]),
            ("mean points", per_scored(self.points[0], 2), per_scored(self.points[1], 2)),
            ("ended at the turn limit", self.limited, self.limited),
        ]
        width = max(len(str(c)) for r in rows for c in r) + 2
        head = f"games {self.games}" + (f", {scored} scored" if self.limited else "")
        lines = [head] + ["".join(str(c).ljust(width) for c in r).rstrip() for r in rows]
        return "\n".join(lines)


def play(env: VecEnv, policy_a: Policy, policy_b: Policy, games: int, patience: int = 100_000) -> Tally:
    """Starts the environment's games again (``env.reset``), plays until ``games`` games have
    ended, and tallies the first ``games`` in the order they ended (by call, then by row). Every
    game ends: a game in which neither agent ever buys ends when its turn number passes the
    environment's ``turn_limit`` and counts in ``Tally.limited`` with no result. Raises
    ``RuntimeError`` when ``patience`` calls pass with no game ending, which a turn limit too
    large for ``patience`` allows."""
    tally = Tally()
    batch = env.reset()
    quiet = 0
    while tally.games < games:
        batch = env.step(act(batch, policy_a, policy_b), out=batch)
        ended = np.flatnonzero(batch.done)
        quiet = 0 if len(ended) else quiet + 1
        if quiet > patience:
            raise RuntimeError(f"no game ended in {patience} calls")
        for i in ended:
            if tally.games < games:
                limited = bool(batch.ended_limit[i])
                tally.add(batch.score[i], batch.outcome[i], int(batch.ended_seat_a[i]), limited=limited)
    return tally
