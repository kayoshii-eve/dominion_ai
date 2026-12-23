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


def test_a_largest_size_below_its_forecast_is_flat_and_without_a_forecast_nothing_holds():
    rng = np.random.default_rng(6)
    runs = ladder(150, 150, noise=5, rng=rng)
    assert judged(runs).verdict == "holds"
    assert rating.judge(runs).verdict == "cannot tell"
    runs.elo[-1] -= 100
    low = judged(runs)
    assert low.verdict == "flat" and rating.says(low.play) == rating.says(low.compute) == "holds"
    runs.elo[-1] += 300
    assert judged(runs).verdict == "holds", "above the forecast is no fault"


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


def test_a_plateau_of_the_smallest_size_leaves_the_play_slope():
    runs = ladder(100, 100)
    runs.elo[0, :, 2:] = runs.elo[0, :, 2:3]
    assert rating.judge(runs).play.mean < 95
    assert rating.judge(runs, plateau=3).play.mean == pytest.approx(100)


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
