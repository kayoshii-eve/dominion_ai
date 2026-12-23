"""Ratings from a table of matches, and what a ladder of runs says of a method
(docs/design/selfplay-base.md, sections 8.3 and 8.4). NumPy only."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Literal

import numpy as np

from dominion.selfplay import kingdoms
from dominion.selfplay.evaluation import Report, student

ANCHOR = "BigMoneyGreening"
"""The player rated 0."""
FLOOR = 50.0
"""Elo per tenfold: below this a slope counts as flat."""
TAKEOFF = 0.76
"""The share of games a run wins against the uniform policy, at the interval's low end, once it has
taken off: 200 Elo."""
ELO = 400 / np.log(10)

Verdict = Literal["holds", "flat", "cannot tell"]


class Results:
    """The matches of ``names`` on one list of kingdoms, ``new_sets`` or ``new_cards``. A match on a
    kingdom of the other list is refused, so no rating mixes the two. ``won[k, i, j]`` is what player
    ``i`` won of its ``played[k, i, j]`` games against ``j`` on kingdom ``k``, a tie as half."""

    def __init__(self, names: Sequence[str], which: Literal["new_sets", "new_cards"]):
        if len(set(names)) != len(names):
            raise ValueError("two players have the same name")
        self.names, self.which = tuple(names), which
        self.kingdoms: tuple[kingdoms.Kingdom, ...] = getattr(kingdoms.split(), which)
        self._at = {k: i for i, k in enumerate(self.kingdoms)}
        self.won = np.zeros((len(self.kingdoms), len(names), len(names)))
        self.played = np.zeros_like(self.won)

    def add(self, first: str, second: str, report: Report) -> None:
        """Adds ``versus(first, second, ...)``."""
        i, j = self.names.index(first), self.names.index(second)
        if i == j:
            raise ValueError(f"{first} against itself says nothing of its rating")
        if not set(report.kingdoms) <= self._at.keys():
            raise ValueError(f"the match was not played on {self.which} alone")
        games = 2 * report.pairs / len(report.kingdoms)
        for kingdom, rate in zip(report.kingdoms, report.rates):
            k = self._at[kingdom]
            self.won[k, i, j] += games * rate
            self.won[k, j, i] += games * (1 - rate)
            self.played[k, i, j] += games
            self.played[k, j, i] += games


@dataclass(frozen=True)
class Ratings:
    """In Elo, the anchor at 0. ``low`` and ``high`` bound the 95% interval of the distance to the anchor."""

    which: str  # the list of kingdoms
    names: tuple[str, ...]
    elo: np.ndarray
    low: np.ndarray
    high: np.ndarray


def bradley_terry(won: np.ndarray, played: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Ratings in natural units, mean 0, from ``won[i, j]`` of ``played[i, j]`` games, and the inverse of
    the information in them. A prior of one tied game, shared among all opponents, keeps an unbeaten
    player finite."""
    n = len(won)
    prior = (1 - np.eye(n)) / n
    won, played = won + prior / 2, played + prior
    r = np.zeros(n)
    for _ in range(50):
        p = expected(r)
        weight = played * p * (1 - p)
        inverse = np.linalg.inv(np.diag(weight.sum(1)) - weight + 1 / n)
        step = inverse @ (won - played * p).sum(1)
        r += np.clip(step, -2, 2)
        if np.abs(step).max() < 1e-6:
            return r, inverse
    raise RuntimeError("the ratings did not converge")


def expected(r: np.ndarray) -> np.ndarray:
    """``[i, j]``: what ``i`` wins against ``j`` by ratings ``r`` in natural units."""
    return 1 / (1 + np.exp(r[None] - r[:, None]))


def rate(results: Results, anchor: str = ANCHOR) -> Ratings:
    """The interval takes the larger of two variances: the binomial one of the games, and the one seen
    between kingdoms, whose games are not independent."""
    played = results.played.sum(0)
    zero = results.names.index(anchor)
    joined = np.arange(len(played)) == zero
    while (more := joined | (played[joined] > 0).any(0)).sum() > joined.sum():
        joined = more
    if not joined.all():
        loose = [name for name, j in zip(results.names, joined) if not j]
        raise ValueError(f"no chain of matches joins {anchor} to {', '.join(loose)}")
    used = results.played.any((1, 2))
    if used.sum() < 2:
        raise ValueError("ratings need matches on two kingdoms")
    r, inverse = bradley_terry(results.won.sum(0), played)
    surprise = (results.won - results.played * expected(r)).sum(2)[used]
    between = inverse @ (surprise.T @ surprise) @ inverse * used.sum() / (used.sum() - 1)

    def to_anchor(cov: np.ndarray) -> np.ndarray:
        return np.diag(cov) + cov[zero, zero] - 2 * cov[zero]

    half = student(int(used.sum()) - 1) * np.sqrt(np.maximum(to_anchor(inverse), to_anchor(between)).clip(0)) * ELO
    elo = (r - r[zero]) * ELO
    return Ratings(results.which, results.names, elo, elo - half, elo + half)


def matchups(rough: np.ndarray) -> np.ndarray:
    """``[i, j]``: how many times players ``i`` and ``j``, of rough ratings ``rough``, are to meet. Each asks
    for its four nearest and for four spread over the whole range: with the nearest alone the ratings
    form a chain whose ends are hardly tied together. The mean player meets 16 opponents, its own and
    those that asked for it, so ``g`` games a player are ``g / 16`` a meeting."""
    n = len(rough)
    apart = np.abs(rough[:, None] - rough[None]) + np.where(np.eye(n) > 0, np.inf, 0)
    spread = np.argsort(rough)[np.linspace(0, n - 1, 4).astype(int)]
    meet = np.zeros((n, n), int)
    for i, near in enumerate(np.argsort(apart, 1)[:, : min(4, n - 1)]):
        for j in (*near, *spread[spread != i]):
            meet[i, j] += 1
            meet[j, i] += 1
    return meet


@dataclass(frozen=True)
class Interval:
    """A mean and its 95% interval; without the runs to tell, nan between the infinities."""

    mean: float
    low: float
    high: float


UNKNOWN = Interval(float("nan"), -np.inf, np.inf)


def _student(mean: float, error: float, freedom: float) -> Interval:
    half = student(freedom) * error
    return Interval(float(mean), float(mean - half), float(mean + half))


def says(slope: Interval) -> Verdict:
    """What one slope says against ``FLOOR``."""
    return "holds" if slope.low > FLOOR else "flat" if slope.high < FLOOR else "cannot tell"


@dataclass(frozen=True)
class Ladder:
    """The runs of one method: ``s`` sizes, ascending, ``r`` seeds of each, and ``p`` amounts of play, each
    twice the last. ``elo`` is nan at a checkpoint that is not to be fitted (``after_takeoff``)."""

    weights: np.ndarray  # (s,) weights a game can move
    decisions: np.ndarray  # (p,)
    seconds: np.ndarray  # (s, p) compute spent by then, on one machine
    elo: np.ndarray  # (s, r, p)

    def lower(self) -> Ladder:
        """Without its largest size."""
        return Ladder(self.weights[:-1], self.decisions, self.seconds[:-1], self.elo[:-1])


def after_takeoff(elo: np.ndarray, uniform_low: np.ndarray) -> np.ndarray:
    """``elo`` with nan before each run's first checkpoint whose ``uniform_low``, the low end of
    ``versus`` the uniform policy on ``new_sets``, reaches ``TAKEOFF``. Both are by checkpoint on the last axis."""
    return np.where(np.logical_or.accumulate(uniform_low >= TAKEOFF, axis=-1), elo, np.nan)


@dataclass(frozen=True)
class Forecast:
    """Where the mean rating of the next size's runs at checkpoint ``point`` is to be, by the smaller sizes."""

    level: Interval
    point: int | None


@dataclass(frozen=True)
class Judgement:
    """``why`` has one reason for each condition of "holds" that is not met, and is empty when it holds.
    Slopes are in Elo per tenfold. ``play``, ``compute``, ``recent`` and the forecast decide; ``size`` and
    ``late`` help to read why. ``recent`` is ``play`` over the last three checkpoints alone, of the runs
    that have all three: a method that grew early and has stopped still has a steep ``play``. ``late`` is
    the size slope at the last amount of play less the one at a quarter of it: above 0, the large sizes
    have not had their play yet. ``largest`` is what the forecast was of. ``left_out`` are the runs, by
    size and seed, that never took off."""

    verdict: Verdict
    why: tuple[str, ...]
    play: Interval
    size: Interval
    compute: Interval
    recent: Interval
    late: Interval
    largest: float
    left_out: tuple[tuple[int, int], ...]


def forecast(smaller: Ladder, weights: float, seeds: int) -> Forecast:
    """For ``seeds`` runs of a size of ``weights``, to be written down before they start. It is of the last
    checkpoint that every run of ``smaller`` has: a large size may start behind and still end on the line."""
    x, level, points = _levels(smaller)
    point = points[-1] if points else None
    if len(x) < 3 or np.ptp(x) == 0:
        return Forecast(UNKNOWN, point)
    level = level[:, -1]
    to = np.log10(weights) - x.mean()
    slope, sd = _line(x, level)
    spread = (x - x.mean()) @ (x - x.mean())
    error = sd * (1 / seeds + 1 / len(x) + to * to / spread) ** 0.5
    return Forecast(_student(level.mean() + slope * to, error, len(x) - 2), point)


def judge(ladder: Ladder, forecast: Forecast | None = None, plateau: int | None = None) -> Judgement:
    """The verdict of section 8.4. "flat" is said of a play or compute slope that lies under ``FLOOR``, and
    of nothing else. "holds" needs every condition that ``why`` names. ``forecast`` is of the ladder's
    largest size, by the others. ``plateau`` is the checkpoint from which the smallest size is flat because
    it is too small, shown by copying a stronger network into it: those points leave the play slopes."""
    has = np.isfinite(ladder.elo)
    gone = ~has.any(2)
    elo = ladder.elo.copy()
    if plateau is not None:
        elo[0, :, plateau:] = np.nan
    doublings = np.log10(ladder.decisions)
    play, recent = _play_slope(doublings, elo), _play_slope(doublings[-3:], elo[:, :, -3:], least=3)
    compute = _compute_slope(ladder)
    point = forecast.point if forecast else None
    largest = float("nan") if point is None else float(ladder.elo[-1][:, point].mean())
    flat_sizes = [s for s, runs in enumerate(ladder.elo) if _play_slope(doublings, runs).mean < FLOOR]

    why = []
    if says(play) != "holds":
        why.append("the play slope is not shown over the floor")
    if says(compute) != "holds":
        why.append("the compute slope is not shown over the floor")
    if np.isnan(recent.mean):
        why.append("the recent slope is unknown")
    elif recent.mean < FLOOR:
        why.append("the recent slope is under the floor")
    if forecast is None or forecast.level.low == -np.inf:
        why.append("there is no forecast")
    elif np.isnan(largest):
        why.append("the largest size is not rated where the forecast is")
    elif largest < forecast.level.low:
        why.append("the largest size is under its forecast")
    if gone[1:].any():
        why.append("a run of a size other than the smallest never took off")
    if (np.logical_or.accumulate(has, axis=2) & ~has).any():
        why.append("a run lacks a rating after its takeoff")
    if any(flat_sizes):  # an index above 0
        why.append("a size other than the smallest is flat")
    elif flat_sizes and plateau is None:
        why.append("the smallest size is flat and no plateau is shown")

    verdict: Verdict = "flat" if "flat" in (says(play), says(compute)) else "cannot tell" if why else "holds"
    x, level, _ = _levels(ladder)
    size = _slope_over_runs(x, level.mean(1)) if len(x) else UNKNOWN
    left_out = tuple((int(s), int(r)) for s, r in np.argwhere(gone))
    return Judgement(verdict, tuple(why), play, size, compute, recent, _late(ladder), largest, left_out)


def _play_slope(x: np.ndarray, elo: np.ndarray, least: int = 2) -> Interval:
    """The mean over the runs of each run's own slope over ``x``, of those with ``least`` points."""
    slopes = []
    for run in elo.reshape(-1, len(x)):
        at = np.isfinite(run)
        if at.sum() >= least:
            slopes.append(_line(x[at], run[at])[0])
    n = len(slopes)
    return _student(np.mean(slopes), np.std(slopes, ddof=1) / n**0.5, n - 1) if n > 1 else UNKNOWN


def _levels(ladder: Ladder) -> tuple[np.ndarray, np.ndarray, tuple[int, ...]]:
    """Each run's log10 weights and ratings at the checkpoints that every run has, and those checkpoints."""
    has = np.isfinite(ladder.elo)
    s, r = np.nonzero(has.any(2))
    points = np.flatnonzero(has[s, r].all(0)) if len(s) else np.zeros(0, int)
    if not len(points):
        return np.zeros(0), np.zeros((0, 0)), ()
    return np.log10(ladder.weights)[s], ladder.elo[s, r][:, points], tuple(points.tolist())


def _late(ladder: Ladder) -> Interval:
    quarter = np.flatnonzero(np.isclose(ladder.decisions, ladder.decisions[-1] / 4))
    if not len(quarter):
        return UNKNOWN
    more = ladder.elo[:, :, -1] - ladder.elo[:, :, quarter[0]]
    s, r = np.nonzero(np.isfinite(more))
    return _slope_over_runs(np.log10(ladder.weights)[s], more[s, r])


def _line(x: np.ndarray, y: np.ndarray) -> tuple[float, float]:
    """The slope of the least-squares line and the spread around it."""
    off = x - x.mean()
    slope = off @ y / (off @ off)
    rest = y - y.mean() - slope * off
    return float(slope), float((rest @ rest / max(len(x) - 2, 1)) ** 0.5)


def _slope_over_runs(x: np.ndarray, y: np.ndarray) -> Interval:
    if len(x) < 3 or np.ptp(x) == 0:
        return UNKNOWN
    slope, sd = _line(x, y)
    off = x - x.mean()
    return _student(slope, sd / (off @ off) ** 0.5, len(x) - 2)


def _compute_slope(ladder: Ladder) -> Interval:
    """The slope of the best size's rating at each amount of compute, a factor 2 apart, a run read between its
    checkpoints and never past them. Each seed in turn is read at the sizes that the other seeds chose, so
    no run is read for having been lucky. The variance is that between the seeds of each size, summed over the
    sizes: the runs of two sizes share nothing."""
    sizes, seeds, _ = ladder.elo.shape
    if seeds < 2:
        return UNKNOWN
    cost = np.log10(ladder.seconds)
    grid = np.arange(cost.min(), cost.max() + 1e-9, np.log10(2))
    read = np.full((sizes, seeds, len(grid)), np.nan)
    for s, r in np.argwhere(np.isfinite(ladder.elo).sum(2) > 0):
        at = np.isfinite(ladder.elo[s, r])
        read[s, r] = np.interp(grid, cost[s, at], ladder.elo[s, r, at], np.nan, np.nan)
    whole = np.isfinite(read).all(1)  # a size is chosen where all of its seeds can be read
    points = np.flatnonzero(whole.any(0))
    if len(points) < 2:
        return UNKNOWN
    others = np.where(whole[:, None], (read.sum(1, keepdims=True) - read) / (seeds - 1), -np.inf)
    best = others.argmax(0)[:, points]  # (r, points)
    seed = np.arange(seeds)[:, None]
    got, x = read[best, seed, points], grid[points]
    slope, _ = _line(x, got.mean(0))
    off = x - x.mean()
    rest = (got - got.mean() - slope * off) * off / (off @ off)
    parts = np.zeros((sizes, seeds))
    np.add.at(parts, (best, np.broadcast_to(seed, best.shape)), rest)
    variance = parts.var(1, ddof=1) / seeds
    if not variance.any():
        return Interval(slope, slope, slope)
    return _student(slope, variance.sum() ** 0.5, variance.sum() ** 2 / (variance @ variance) * (seeds - 1))
