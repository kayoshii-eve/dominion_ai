"""``dominion.evaluate``: which games it measures, the value of each, and the arithmetic."""

import numpy as np
import pytest

from dominion import bots
from dominion.evaluate import Evaluation, compare, evaluate, evaluate_goals
from dominion.solitaire import SETS, decline

KINGDOM = SETS["First Game"]


def smithy(seed=1, games=48, **options):
    return evaluate_goals(bots.BigSmithy(0), KINGDOM, seed, games, **options)


def same(a, b):
    return all(np.array_equal(a[g].values, b[g].values) and np.array_equal(a[g].reached, b[g].reached) for g in a)


def nothing(obs, mask):
    return decline(mask)[0]


def test_the_result_does_not_depend_on_the_number_of_rows():
    one = smithy(rows=5)
    assert same(one, smithy(rows=48))
    assert same(one, smithy(rows=200))
    assert all(len(one[g].values) == 48 for g in one)


def test_the_same_seed_gives_the_same_result_and_another_seed_other_games():
    first = smithy(seed=3)
    assert same(first, smithy(seed=3))
    assert not same(first, smithy(seed=4))


@pytest.mark.parametrize("goal", (1, 2))
def test_a_game_past_the_cap_counts_as_the_cap_and_as_not_reached(goal):
    """The turns of an uncapped run, then a cap that falls among them: the learner sits at either
    seat, and a goal reached on the cap's own turn is reached."""
    free = evaluate(bots.BigSmithy(0), KINGDOM, goal, 1, 48)
    assert free.reached.all()
    cap = int(np.median(free.values))
    assert (free.values == cap).sum() > 1 and (free.values > cap).any()
    capped = evaluate(bots.BigSmithy(0), KINGDOM, goal, 1, 48, cap=cap)
    np.testing.assert_array_equal(capped.values, np.minimum(free.values, cap))
    np.testing.assert_array_equal(capped.reached, free.values <= cap)


def test_a_goal_never_reached_counts_as_the_cap():
    idle = evaluate_goals(nothing, KINGDOM, 1, 8, cap=7)
    for goal in (1, 2, 3):
        assert not idle[goal].reached.any()
        np.testing.assert_array_equal(idle[goal].values, np.full(8, 7))
    # BigMoney ends every game on the Provinces, never on three empty piles.
    money = evaluate_goals(bots.BigMoneyRule(0), KINGDOM, 1, 8)
    assert money[2].reached.all() and (money[1].values < money[2].values).all()
    assert not money[3].reached.any()
    np.testing.assert_array_equal(money[3].values, np.full(8, 100))


def synthetic(values, reached=None):
    values = np.array(values, np.int64)
    return Evaluation(values, np.ones(len(values), bool) if reached is None else np.array(reached))


def test_the_interval_of_two_samples_of_known_means_and_variances():
    # Means 3 and 4, sample variances 2.5 over 5 values and 2 over 2: standard error sqrt(1.5).
    d = compare(synthetic([1, 2, 3, 4, 5]), synthetic([3, 5]))
    assert d.mean == pytest.approx(-1.0)
    assert d.low == pytest.approx(-1.0 - 1.96 * 1.5**0.5)
    assert d.high == pytest.approx(-1.0 + 1.96 * 1.5**0.5)


def test_a_summary_of_four_games_one_of_which_did_not_reach_the_goal():
    s = synthetic([3, 5, 100, 9], [True, True, False, True]).summary()
    assert (s.games, s.reached, s.median) == (4, 3, 5)
    assert s.mean_reached == pytest.approx(17 / 3)
    assert (s.p10, s.p90) == (pytest.approx(3.4), pytest.approx(8.2))
    assert s.mean == pytest.approx(29.25)
    # Squared distances from 29.25 add to 6692.75; over 3, then over 4 games.
    assert s.stderr == pytest.approx((6692.75 / 3 / 4) ** 0.5)
