"""Evaluation of a solitaire policy (docs/design/stage1-learner.md): one value per game,
``min(T, C)``, over the games numbered 0 to N-1 of a kingdom and seed.

``T`` is the learner's own turn that reached the goal and ``C`` the cap. A game that does not
reach the goal by turn ``C``, cut there or ended by the rules without it, counts as ``C`` and as
not reached. The goals are those of docs/design/one-player-form.md: 1 the learner holds 4 Provinces,
2 it holds 8, 3 the game ended on three empty piles. ``evaluate`` also takes the strength goals
of ``dominion.solitaire_env`` (4 and 5), and a ``TurnMeter`` that measures the games' turns.

The games are chosen by number, so the result does not depend on the number of rows, as long as
the policy's answer to a row depends on that row alone. A policy that draws random numbers
breaks that wherever a draw decides an answer, as ``bots.RuleBot`` does at a choice inside a
card. The first N games to end would lean towards short games.

Only NumPy is needed.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass

import numpy as np

from dominion.batch import VecEnv
from dominion.solitaire import PROVINCE_GOALS, Driver, Ended
from dominion.solitaire_env import STRENGTH_GOALS, TurnMeter

__all__ = ["CAP", "GOALS", "Difference", "Evaluation", "Summary", "compare", "evaluate", "evaluate_goals"]

CAP = 100
"""The default cap ``C`` in the learner's own turns."""
ROWS = 64
_Z95 = 1.96

GOALS: dict[int, Callable[[Ended], int | None]] = {
    1: lambda game: game.provinces.get(PROVINCE_GOALS[0]),
    2: lambda game: game.provinces.get(PROVINCE_GOALS[1]),
    3: lambda game: game.piles,
}
"""Each goal's number to the own turn on which a finished game reached it, or ``None``."""


@dataclass(frozen=True)
class Summary:
    """``reached`` of ``games`` games reached the goal. ``mean_reached``, ``median``, ``p10`` and
    ``p90`` are over those alone (nan when there is none); ``mean`` and ``stderr`` are of
    ``min(T, C)`` over all games."""

    games: int
    reached: int
    mean_reached: float
    median: float
    p10: float
    p90: float
    mean: float
    stderr: float


@dataclass(frozen=True)
class Evaluation:
    """One goal's result. Entry ``k`` of each array is game number ``k``: ``values`` is
    ``min(T, C)`` and ``reached`` is whether the goal was reached by turn ``C``."""

    values: np.ndarray
    reached: np.ndarray

    def summary(self) -> Summary:
        turns = self.values[self.reached]
        if len(turns):
            mean_reached, median = float(turns.mean()), float(np.median(turns))
            p10, p90 = (float(p) for p in np.percentile(turns, (10, 90)))
        else:
            mean_reached = median = p10 = p90 = float("nan")
        n = len(self.values)
        stderr = float(self.values.std(ddof=1) / np.sqrt(n))
        return Summary(n, len(turns), mean_reached, median, p10, p90, float(self.values.mean()), stderr)


@dataclass(frozen=True)
class Difference:
    """``mean`` is the first mean of ``min(T, C)`` minus the second, so below 0 the first is the
    faster; ``low`` and ``high`` bound its 95% interval."""

    mean: float
    low: float
    high: float


def compare(first: Evaluation, second: Evaluation) -> Difference:
    """The difference of two evaluations as two independent samples, normal approximation. Two
    policies on one seed share shuffles until their answers differ, which is not used."""
    a, b = first.values, second.values
    mean = float(a.mean() - b.mean())
    half = _Z95 * float(np.sqrt(a.var(ddof=1) / len(a) + b.var(ddof=1) / len(b)))
    return Difference(mean, mean - half, mean + half)


def evaluate_goals(
    policy: Callable[[np.ndarray, np.ndarray], np.ndarray],
    kingdom: Sequence[str],
    seed: int,
    games: int = 2000,
    *,
    cap: int = CAP,
    rows: int = ROWS,
    meter: TurnMeter | None = None,
) -> dict[int, Evaluation]:
    """Plays games 0 to ``games`` - 1 of ``seed`` on ``kingdom`` (ten card names) with
    ``policy(obs, mask) -> actions`` as the learner of ``dominion.solitaire.Driver``, up to
    ``rows`` at a time, and returns every goal of ``GOALS`` from those same games. ``meter``
    sees every row of the learner."""
    # A turn number counts both seats' turns, so 2 * cap gives either seat its own turn ``cap``.
    env = VecEnv(min(rows, games), seed, kingdom=kingdom, turn_limit=2 * cap)
    driver = Driver(env)
    finished: list[Ended | None] = [None] * games
    left = games
    while left:
        if meter is not None and len(driver.rows):
            meter.see(driver.game.astype(np.int64), driver.obs)
        actions = policy(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64)
        for ended in driver.step(actions):
            if ended.game < games:
                finished[ended.game] = ended
                left -= 1

    out = {}
    for goal, turn_of in GOALS.items():
        turns = [turn_of(g) for g in finished]
        reached = np.array([t is not None and t <= cap for t in turns])
        values = np.array([t if r else cap for t, r in zip(turns, reached)], np.int64)
        out[goal] = Evaluation(values, reached)
    return out


def evaluate(
    policy: Callable[[np.ndarray, np.ndarray], np.ndarray],
    kingdom: Sequence[str],
    goal: int,
    seed: int,
    games: int = 2000,
    *,
    cap: int = CAP,
    rows: int = ROWS,
    meter: TurnMeter | None = None,
) -> Evaluation:
    """``evaluate_goals`` for one goal, or the evaluation of a strength goal."""
    if goal not in STRENGTH_GOALS:
        return evaluate_goals(policy, kingdom, seed, games, cap=cap, rows=rows, meter=meter)[goal]
    meter = meter or TurnMeter(games, cap)
    evaluate_goals(policy, kingdom, seed, games, cap=cap, rows=rows, meter=meter)
    first = meter.first[goal]
    return Evaluation(np.minimum(first, cap), first <= cap)
