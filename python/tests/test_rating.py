"""Ratings and the verdict on a ladder, from planted truths (dominion.selfplay.rating)."""

import numpy as np
import pytest

from dominion.bots import GREENING, FixedBot, with_terminal
from dominion.selfplay import kingdoms, rating
from dominion.selfplay.evaluation import Habits, Report, student, versus

SPLIT = kingdoms.split()
NOTHING = Habits(*[float("nan")] * 4)


def report(rates, sets=SPLIT.new_sets, games=2):
    names = tuple(sets[: len(rates)])
    return Report(len(names) * games // 2, float(np.mean(rates)), 0, 1, 0, NOTHING, names, tuple(rates))


def played(true, rng, games=2, spread=0.0):
    """A table of ``games`` games on each of 100 kingdoms between all pairs of players rated ``true``."""
    names = [rating.ANCHOR, *(f"p{i}" for i in range(1, len(true)))]
    table = rating.Results(names, "new_sets")
    r = true + spread * rng.normal(size=(100, len(true)))
    for i in range(len(true)):
        for j in range(i):
            wins = rng.binomial(games, 1 / (1 + 10 ** ((r[:, j] - r[:, i]) / 400)))
            table.add(names[i], names[j], report(wins / games, games=games))
    return table


def test_known_ratings_come_back_within_their_intervals():
    true, rng = np.array([0, -250, -60, 40, 130, 300, 520]), np.random.default_rng(1)
    hits, off = [], []
    for _ in range(60):
        got = rating.rate(played(true, rng))
        assert got.elo[0] == got.low[0] == got.high[0] == 0
        hits.append(((got.low <= true) & (true <= got.high))[1:])
        off.append(got.elo - true)
    assert 0.91 <= np.mean(hits) <= 0.99  # 360 intervals of 95%
    assert np.abs(np.mean(off, 0)).max() < 8


def test_two_kingdoms_that_disagree_widen_the_interval_by_student_of_one_freedom():
    table = rating.Results([rating.ANCHOR, "a"], "new_sets")
    table.add("a", rating.ANCHOR, report([0.8, 0.4], games=10000))
    got = rating.rate(table)
    # The mean rate 0.6 has a variance of 0.04 between the kingdoms; a logit divides it by (0.6 * 0.4) ** 2.
    assert got.high[1] - got.elo[1] == pytest.approx(student(1) * 0.2 / 0.24 * rating.ELO, rel=0.01)


def test_three_wins_in_four_are_191_elo():
    table = rating.Results([rating.ANCHOR, "a"], "new_sets")
    table.add("a", rating.ANCHOR, report([0.75] * 100, games=400))
    assert rating.rate(table).elo[1] == pytest.approx(400 * np.log10(3), abs=0.1)


def test_kingdoms_that_favour_different_players_widen_the_interval():
    rng, true = np.random.default_rng(2), np.array([0, 100, 200])
    even, uneven = (rating.rate(played(true, rng, games=20, spread=s)) for s in (0, 200))
    assert ((uneven.high - uneven.low)[1:] > 1.5 * (even.high - even.low)[1:]).all()


def test_swapping_the_names_of_a_match_does_not_change_the_ratings():
    smithy, money = FixedBot(with_terminal("Smithy"), ("Smithy",)), FixedBot(GREENING, ())
    sets, got = [k for k in SPLIT.new_sets if "Smithy" in k][:6], []
    for swap in (False, True):
        table = rating.Results(["smithy", rating.ANCHOR], "new_sets")
        if swap:
            table.add(rating.ANCHOR, "smithy", versus(money, smithy, sets, 5, 1))
        else:
            table.add("smithy", rating.ANCHOR, versus(smithy, money, sets, 5, 1))
        got.append(rating.rate(table))
    np.testing.assert_allclose(got[0].elo, got[1].elo, atol=1e-6)
    np.testing.assert_allclose(got[0].high, got[1].high, atol=1e-6)
    assert got[0].elo[0] > 0


def test_an_unbeaten_player_is_finite_and_its_interval_says_how_little_is_known():
    table = rating.Results([rating.ANCHOR, "a"], "new_sets")
    table.add("a", rating.ANCHOR, report([1.0] * 50))
    got = rating.rate(table)
    assert np.isfinite(got.elo[1]) and got.high[1] - got.low[1] > 400


def test_a_table_holds_one_list_of_kingdoms():
    for which, other in (("new_sets", SPLIT.new_cards), ("new_cards", SPLIT.new_sets)):
        table = rating.Results([rating.ANCHOR, "a"], which)
        table.add("a", rating.ANCHOR, report([1.0, 0.5], getattr(SPLIT, which)))
        assert rating.rate(table).which == which
        with pytest.raises(ValueError, match=which):
            table.add("a", rating.ANCHOR, report([1.0, 0.5], other))


def test_players_that_no_match_joins_to_the_anchor_are_refused():
    table = rating.Results([rating.ANCHOR, "a", "b", "c"], "new_sets")
    table.add("a", rating.ANCHOR, report([0.5, 1.0]))
    table.add("b", "c", report([0.5, 1.0]))
    with pytest.raises(ValueError, match="b, c"):
        rating.rate(table)


def test_matchups_give_every_player_near_and_far_opponents():
    rough = np.random.default_rng(3).normal(0, 200, 40)
    meet = rating.matchups(rough)
    np.testing.assert_array_equal(meet, meet.T)
    assert (np.diag(meet) == 0).all() and meet.sum(1).min() >= 7
    order = np.argsort(rough)
    assert (meet[order[0]] > 0)[order[1:5]].all() and meet[order[0], order[-1]] > 0


WEIGHTS = 6e4 * 4.0 ** np.arange(5)
DECISIONS = 4e6 * 2.0 ** np.arange(5)
SECONDS = (WEIGHTS[:, None] / 6e4) ** 0.6 * DECISIONS * 4e-5


def ladder(size, play, seeds=3, noise=0.0, rng=None):
    x, y = np.log10(WEIGHTS / WEIGHTS[0]), np.log10(DECISIONS / DECISIONS[0])
    elo = np.broadcast_to(size * x[:, None, None] + play * y, (5, seeds, 5)).copy()
    if rng is not None:
        elo += noise * rng.normal(size=(5, seeds, 1)) + noise / 2 * rng.normal(size=elo.shape)
    return rating.Ladder(WEIGHTS, DECISIONS, SECONDS, elo)


def judged(runs, **more):
    return rating.judge(runs, rating.forecast(runs.lower(), runs.weights[-1], runs.elo.shape[1]), **more)


def test_planted_slopes_get_the_verdicts_the_design_states():
    rng, trials = np.random.default_rng(4), 200
    for slope, verdict, least in ((0, "flat", 0.98), (50, "cannot tell", 0.88), (100, "holds", 0.85)):
        said = [judged(ladder(slope, slope, noise=40, rng=rng)) for _ in range(trials)]
        assert np.mean([j.verdict == verdict for j in said]) >= least, slope
        for name in ("size", "play"):
            fits = [getattr(j, name) for j in said]
            assert np.mean([f.mean for f in fits]) == pytest.approx(slope, abs=3)
            assert 0.9 <= np.mean([f.low <= slope <= f.high for f in fits]) <= 0.99


def test_the_compute_slope_is_not_raised_by_reading_the_lucky_run():
    rng = np.random.default_rng(5)
    fits = [rating.judge(ladder(0, 0, noise=40, rng=rng)).compute for _ in range(300)]
    assert np.mean([f.mean for f in fits]) == pytest.approx(0, abs=4)
    assert 0.9 <= np.mean([f.low <= 0 <= f.high for f in fits]) <= 0.99


def test_the_compute_slope_is_of_the_best_size_at_each_amount():
    # A size costs nothing in strength at equal play, so the smallest is the best while it lasts.
    x = np.log10(DECISIONS / DECISIONS[0])
    runs = ladder(0, 100)
    elo = runs.elo - 1000 * np.arange(5)[:, None, None]
    small = rating.Ladder(WEIGHTS[:1], DECISIONS, SECONDS[:1], runs.elo[:1])
    assert rating.judge(small).compute.mean == pytest.approx(100)
    one_cost = rating.Ladder(WEIGHTS, DECISIONS, np.tile(DECISIONS, (5, 1)), elo)
    assert rating.judge(one_cost).compute.mean == pytest.approx(100)
    worst_first = rating.Ladder(WEIGHTS, DECISIONS, np.tile(DECISIONS, (5, 1)), elo[::-1] + 50 * x)
    assert rating.judge(worst_first).compute.mean == pytest.approx(150)


UNDER = "the largest size is under its forecast"
HOLE = "a run lacks a rating after its takeoff"
BIG_FLAT = "a size other than the smallest is flat"


def test_a_largest_size_below_its_forecast_cannot_tell_and_without_a_forecast_nothing_holds():
    rng = np.random.default_rng(6)
    runs = ladder(150, 150, noise=5, rng=rng)
    assert judged(runs).verdict == "holds" and judged(runs).why == ()
    assert rating.judge(runs).why == ("there is no forecast",)
    runs.elo[-1] -= 100
    low = judged(runs)
    assert (low.verdict, low.why) == ("cannot tell", (UNDER,))
    runs.elo[-1] += 300
    assert judged(runs).verdict == "holds", "above the forecast is no fault"


def test_flat_is_said_of_a_slope_under_the_floor_and_of_nothing_else():
    flat = judged(ladder(0, 0, noise=5, rng=np.random.default_rng(6)))
    assert flat.verdict == "flat" and "the play slope is not shown over the floor" in flat.why


def test_the_forecast_is_compared_at_the_last_checkpoint_so_a_size_that_starts_behind_passes():
    runs = ladder(100, 100, noise=2, rng=np.random.default_rng(11))
    runs.elo[-1] -= np.array([250, 150, 75, 25, 0])
    got = judged(runs)
    assert got.verdict == "holds" and got.largest == pytest.approx(runs.elo[-1, :, -1].mean())


def test_the_forecast_of_a_run_holds_a_new_run_as_often_as_it_says():
    rng, inside = np.random.default_rng(12), []
    for _ in range(600):
        runs = ladder(100, 100, noise=40, rng=rng)
        level = rating.forecast(runs.lower(), WEIGHTS[-1], seeds=1).level
        inside.append(level.low <= runs.elo[-1, 0, -1] <= level.high)
    assert 0.92 <= np.mean(inside) <= 0.98


def test_a_run_that_lacks_a_rating_after_its_takeoff_does_not_hold():
    for lost in ((slice(1, None), slice(None), 4), (3, 0, slice(2, None)), (0, 1, 2)):
        runs = ladder(150, 150, noise=1, rng=np.random.default_rng(13))
        runs.elo[lost] = np.nan
        assert HOLE in judged(runs).why, lost
    runs = ladder(150, 150, noise=1, rng=np.random.default_rng(13))
    runs.elo[:, :, :2] = np.nan
    assert judged(runs).verdict == "holds", "before the takeoff nothing is missing"


def test_the_recent_slope_must_reach_the_floor_and_an_interval_that_reaches_it_is_not_enough():
    runs = ladder(150, 400)
    step = np.log10(2)
    runs.elo[:, :, 3:] = runs.elo[:, :, 2:3] + np.array([-70, 30, 130])[:, None] * step * np.arange(1, 3)
    got = judged(runs)
    assert got.recent.mean == pytest.approx(30) and got.recent.high > rating.FLOOR
    assert got.why == ("the recent slope is under the floor",) and got.verdict == "cannot tell"


@pytest.mark.parametrize("sizes, plateau, why", [
    ([0], None, ("the smallest size is flat and no plateau is shown",)),
    ([0], 1, ()),
    ([0, 1], 1, (BIG_FLAT,)),
    ([3], 1, (BIG_FLAT,)),
])  # fmt: skip
def test_only_the_smallest_size_may_be_flat_and_only_with_its_plateau_shown(sizes, plateau, why):
    runs = ladder(200, 200)
    runs.elo[sizes] = runs.elo[sizes, :, 0:1]
    # The forecast is of the line, so that a flat size says nothing of the largest one.
    got = rating.judge(runs, rating.Forecast(rating.Interval(0, 0, 0), 4), plateau)
    assert got.why == why


def test_a_run_that_never_took_off_is_named_and_only_the_smallest_size_may_have_one():
    runs = ladder(150, 150, noise=5, rng=np.random.default_rng(7))
    runs.elo[0] = np.nan
    small = judged(runs)
    assert small.verdict == "holds" and small.left_out == ((0, 0), (0, 1), (0, 2))
    runs.elo[2, 1] = np.nan
    assert judged(runs).verdict == "cannot tell"
    runs.elo[:] = np.nan
    assert judged(runs).verdict == "cannot tell"


def test_points_before_takeoff_are_left_out_and_later_dips_are_not():
    low = np.array([[0.5, 0.7, 0.76, 0.75, 0.9], [0.1] * 5])
    kept = np.isfinite(rating.after_takeoff(np.zeros((2, 5)), low))
    np.testing.assert_array_equal(kept, [[False, False, True, True, True], [False] * 5])


def test_a_plateau_takes_the_points_of_the_smallest_size_alone_out_of_the_play_slope():
    runs = ladder(100, 100)
    runs.elo[0, :, 2:] = runs.elo[0, :, 2:3]
    runs.elo[1:, :, 3:] += 200 * np.log10(DECISIONS / DECISIONS[2])[3:]
    assert rating.judge(runs, plateau=3).play.mean == pytest.approx(rating.judge(rating.Ladder(
        WEIGHTS[1:], DECISIONS, SECONDS[1:], runs.elo[1:])).play.mean * 0.8 + 100 * 0.2)  # fmt: skip


def test_the_late_slope_is_read_against_a_quarter_of_the_play():
    runs, x = ladder(100, 100), np.log10(WEIGHTS / WEIGHTS[0])
    runs.elo[:, :, -2:] += 40 * x[:, None, None]  # owed since before the last doubling
    assert rating.judge(runs).late.mean == pytest.approx(40)


def test_the_compute_interval_of_one_size_is_that_of_its_seeds_slopes():
    runs = ladder(0, 100)
    elo = runs.elo[:1] + np.array([-30, 0, 30])[:, None] * np.log10(DECISIONS / DECISIONS[0])
    got = rating.judge(rating.Ladder(WEIGHTS[:1], DECISIONS, SECONDS[:1], elo))
    for slope in (got.compute, got.play):
        assert (slope.mean, slope.low) == pytest.approx((100, 100 - student(2) * 30 / 3**0.5))


def test_the_size_interval_has_the_freedom_of_a_fitted_line():
    elo = np.broadcast_to(np.array([0, 60, 0]) + 100 * np.log10(WEIGHTS[:3] / WEIGHTS[0]), (5, 1, 3)).T
    got = rating.judge(rating.Ladder(WEIGHTS[:3], DECISIONS, SECONDS[:3], elo)).size
    off = np.log10(4)
    assert got.high - got.mean == pytest.approx(student(1) * (60**2 * 2 / 3 / (2 * off**2)) ** 0.5)


def test_growth_that_stopped_shows_in_the_recent_slope_and_growth_owed_in_the_late_one():
    stopped = ladder(100, 200, noise=5, rng=np.random.default_rng(8))
    stopped.elo[:, :, 3:] = stopped.elo[:, :, 2:3]
    j = rating.judge(stopped)
    assert rating.says(j.play) == rating.says(j.compute) == "holds" and j.recent.high < 50
    assert judged(stopped).verdict == "cannot tell"
    owed = ladder(100, 100, noise=5, rng=np.random.default_rng(9))
    assert rating.judge(owed).late.low < 0 < rating.judge(owed).late.high
    owed.elo[:, :, -1] += 100 * np.log10(WEIGHTS / WEIGHTS[0])[:, None]
    assert rating.judge(owed).late.low > 50


def test_too_few_checkpoints_to_see_recent_growth_never_hold():
    runs = ladder(150, 150, noise=1, rng=np.random.default_rng(10))
    short = rating.Ladder(WEIGHTS, DECISIONS[:2], SECONDS[:, :2], runs.elo[:, :, :2])
    young = rating.Ladder(WEIGHTS, DECISIONS, SECONDS, runs.elo.copy())
    young.elo[:, :, :3] = np.nan
    for few in (short, young):
        j = judged(few)
        assert rating.says(j.play) == rating.says(j.compute) == "holds" and np.isnan(j.recent.mean)
        assert j.verdict == "cannot tell"
    assert judged(runs).verdict == "holds"


def test_the_quantiles_are_those_of_the_published_table():
    for freedom, t in ((1, 12.706), (2, 4.303), (3, 3.182), (4, 2.776), (9, 2.262), (10, 2.228), (30, 2.042), (120, 1.980)):
        assert student(freedom) == pytest.approx(t, abs=6e-4)
    assert student(3) < student(2.5) < student(2)
