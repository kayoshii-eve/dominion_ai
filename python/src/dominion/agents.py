"""Two agents over one batch: agent A answers the rows of its seat, agent B the others.

Each game seats agent A from the run's seed (``Batch.seat_a``), alternating from one game
number to the next, so A goes first in every other game without the caller doing anything.
A policy is a callable ``policy(obs, mask) -> actions`` over the rows it answers.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np

from dominion.batch import Batch, VecEnv

Policy = Callable[[np.ndarray, np.ndarray], np.ndarray]


def split(batch: Batch) -> tuple[np.ndarray, np.ndarray]:
    """The row indices agent A answers and those agent B answers."""
    a = batch.seat == batch.seat_a
    return np.flatnonzero(a), np.flatnonzero(~a)


def join(n: int, rows_a: np.ndarray, actions_a: np.ndarray, rows_b: np.ndarray, actions_b: np.ndarray) -> np.ndarray:
    """One action per row from the two agents' answers. Every row must be answered once."""
    out = np.zeros(n, np.int64)
    seen = np.zeros(n, np.int64)
    for rows, actions in ((rows_a, actions_a), (rows_b, actions_b)):
        actions = np.asarray(actions)
        if actions.shape != rows.shape:
            raise ValueError(f"{rows.shape[0]} rows answered with {actions.shape} actions")
        out[rows] = actions
        np.add.at(seen, rows, 1)
    if not (seen == 1).all():
        raise ValueError("every row must be answered by exactly one agent")
    return out


def act(batch: Batch, policy_a: Policy, policy_b: Policy) -> np.ndarray:
    """Asks each agent about its rows only and joins the answers. Each policy receives copies of
    its rows' ``obs`` and ``mask`` and nothing else."""
    rows_a, rows_b = split(batch)
    answers = []
    for rows, policy in ((rows_a, policy_a), (rows_b, policy_b)):
        answers.append(policy(batch.obs[rows], batch.mask[rows]) if len(rows) else np.zeros(0, np.int64))
    return join(len(batch.seat), rows_a, answers[0], rows_b, answers[1])


@dataclass
class Tally:
    """Results of complete games for agents A and B."""

    games: int = 0
    wins: list[int] = field(default_factory=lambda: [0, 0])
    ties: int = 0
    first: list[int] = field(default_factory=lambda: [0, 0])
    wins_first: list[int] = field(default_factory=lambda: [0, 0])
    points: list[int] = field(default_factory=lambda: [0, 0])

    def add(self, score: np.ndarray, outcome: np.ndarray, seat_a: int) -> None:
        seats = (seat_a, 1 - seat_a)
        self.games += 1
        self.first[seats.index(0)] += 1
        for agent, seat in enumerate(seats):
            self.points[agent] += int(score[seat])
            if outcome[seat] == 1:
                self.wins[agent] += 1
                self.wins_first[agent] += seat == 0
        self.ties += int(outcome[0] == 0)

    def table(self, names: tuple[str, str] = ("A", "B")) -> str:
        g = max(self.games, 1)
        rows = [
            ("agent", names[0], names[1]),
            ("wins", self.wins[0], self.wins[1]),
            ("ties", self.ties, self.ties),
            ("losses", self.wins[1], self.wins[0]),
            ("win rate", f"{self.wins[0] / g:.4f}", f"{self.wins[1] / g:.4f}"),
            ("games going first", self.first[0], self.first[1]),
            ("wins going first", self.wins_first[0], self.wins_first[1]),
            ("wins going second", self.wins[0] - self.wins_first[0], self.wins[1] - self.wins_first[1]),
            ("mean points", f"{self.points[0] / g:.2f}", f"{self.points[1] / g:.2f}"),
        ]
        width = max(len(str(c)) for r in rows for c in r) + 2
        lines = [f"games {self.games}"] + ["".join(str(c).ljust(width) for c in r).rstrip() for r in rows]
        return "\n".join(lines)


def play(env: VecEnv, policy_a: Policy, policy_b: Policy, games: int, patience: int = 100_000) -> Tally:
    """Plays until ``games`` games have ended and tallies the first ``games``, in the order they
    ended (by call, then by row). Raises ``RuntimeError`` when ``patience`` calls pass with no
    game ending, as when both agents never buy."""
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
                tally.add(batch.score[i], batch.outcome[i], int(batch.ended_seat_a[i]))
    return tally
