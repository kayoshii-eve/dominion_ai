"""Way B's tree through Python (dominion.selfplay.tree). Its rules are tested in python/rust/search/tests.rs."""

import numpy as np
import pytest

import dominion
from dominion import layout
from dominion.bots import BigMoneyGreening
from dominion.selfplay import kingdoms
from dominion.selfplay.collect import TURN_CAP
from dominion.selfplay.search import Leaves, SearchConfig
from dominion.selfplay.tokens import SCENE_NUMBERS, tokenize
from dominion.selfplay.tree import Tree

QUIET = SearchConfig(simulations=48, noise_share=0)
PROVINCE = dominion.card_number("Province")


def even(obs, mask):
    count = mask.sum(1)
    legal = np.arange(int(count.max())) < count[:, None]
    return Leaves((legal / count[:, None]).astype(np.float32), np.zeros(len(obs), np.float32))


def from_row(obs, mask):
    """Priors and values that change with the row."""
    weight = np.sin(np.arange(1, obs.shape[1] + 1))
    value = np.sin(obs @ weight).astype(np.float32)
    count = mask.sum(1)
    raw = np.where(np.arange(int(count.max())) < count[:, None], 1.5 + np.sin(np.arange(count.max()) + value[:, None]), 0)
    return Leaves((raw / raw.sum(1, keepdims=True)).astype(np.float32), value)


@pytest.fixture(scope="module")
def env():
    """24 games of training kingdoms, 45 uniform decisions in."""
    split, rng = kingdoms.split(), np.random.default_rng(4)
    env = dominion.VecEnv(24, 4, kingdoms=[split.draw(rng) for _ in range(24)], turn_limit=TURN_CAP)
    policy, batch = dominion.policies.Uniform(4), env.reset()
    for _ in range(45):
        batch = env.step(policy(batch.obs, batch.mask))
    return env, batch


def same(a, b):
    return all(np.array_equal(x.visits, y.visits) and x.value == y.value for x, y in zip(a, b, strict=True))


def test_the_first_leaves_are_the_roots_own_rows_and_every_simulation_visits_a_legal_action(env):
    env, batch = env
    rows, asked = np.array([7, 2, 19]), []

    def evaluate(obs, mask):
        asked.append((obs.copy(), mask.copy()))
        return even(obs, mask)

    found = Tree(QUIET).run(env.sample_game, rows, evaluate, 1)
    np.testing.assert_array_equal(asked[0][0], batch.obs[rows])
    np.testing.assert_array_equal(asked[0][1], batch.mask[rows])
    assert len(asked) <= QUIET.simulations + 1 and all(m.any(1).all() for _, m in asked)
    for row, s in zip(rows, found, strict=True):
        assert s.visits.dtype == np.int32 and len(s.visits) == batch.mask[row].sum()
        assert s.visits.sum() == QUIET.simulations and -1 <= s.value <= 1


def test_the_answer_follows_the_seed_and_the_row_not_the_threads_or_the_other_rows(env):
    env, _ = env
    every, noisy = np.arange(24), SearchConfig(simulations=24)
    tree = Tree(noisy, threads=1)
    one = tree.run(env.sample_game, every, from_row, 5)
    assert same(one, Tree(noisy, threads=8).run(env.sample_game, every, from_row, 5))
    assert same(one[9:12], tree.run(env.sample_game, every[9:12], from_row, 5))
    assert not same(one, tree.run(env.sample_game, every, from_row, 6))


def test_cards_the_deciding_player_cannot_see_change_nothing(env):
    env, batch = env
    every = np.arange(24)

    def world(shift):
        return lambda row, _: env.debug_true_game(row, 0).determinize(int(batch.seat[row]), row + shift)

    others = [world(shift)(3, 0).observe(1 - int(batch.seat[3]))[0] for shift in (0, 100)]
    assert not np.array_equal(*others), "the two worlds differ in the other player's cards"
    real = Tree(QUIET).run(lambda row, _: env.debug_true_game(row, 0), every, from_row, 5)
    for shift in (0, 100):
        assert same(real, Tree(QUIET).run(world(shift), every, from_row, 5))


def test_the_last_province_is_bought_when_it_wins_and_left_when_it_loses():
    env = dominion.VecEnv(64, 2, kingdom=kingdoms.split().draw(np.random.default_rng(1)), turn_limit=TURN_CAP)
    policy, batch = BigMoneyGreening(2), env.reset()
    mine, theirs = SCENE_NUMBERS.index("my_points"), SCENE_NUMBERS.index("other_points")
    tree, seen = Tree(SearchConfig(simulations=200, noise_share=0)), {True: 0, False: 0}
    for _ in range(400):
        t = tokenize(batch.obs, batch.mask)
        supply = layout.get(batch.obs, "known")[:, layout.ZONES.index("supply")]
        left = (supply * (layout.get(batch.obs, "card") == PROVINCE)).sum(1)
        ahead = np.rint(10 * (t.scene_numbers[:, mine] - t.scene_numbers[:, theirs])) + 6
        offered = batch.mask[:, dominion.FIRST_CARD + PROVINCE] & (left == 1) & (layout.get(batch.obs, "turn_buys") == 1)
        rows = np.flatnonzero(offered & (ahead != 0))
        for row, s in zip(rows, tree.run(env.sample_game, rows, even, 1), strict=True):
            bought = np.flatnonzero(batch.mask[row])[s.visits.argmax()] == dominion.FIRST_CARD + PROVINCE
            assert bought == (ahead[row] > 0), f"{ahead[row]} points ahead with it: {s}"
            seen[bool(bought)] += 1
        batch = env.step(policy(batch.obs, batch.mask))
    assert min(seen.values()) >= 5, seen


def test_noise_is_the_roots_alone_and_can_be_left_out(env):
    env, _ = env
    every = np.arange(24)
    quiet = [Tree(SearchConfig(simulations=2, noise_share=0)).run(env.sample_game, every, even, s) for s in (1, 2)]
    noisy = [Tree(SearchConfig(simulations=2)).run(env.sample_game, every, even, s) for s in (1, 2)]
    first = [[s.visits.tolist() for s in run] for run in (*quiet, *noisy)]
    assert first[0] == first[1], "two walks with even priors try the first two actions whatever is dealt"
    assert first[2] != first[3] and first[2] != first[0]


def test_what_a_search_refuses(env):
    env, _ = env
    rows = np.arange(2)
    for bad in ({"simulations": 0}, {"explore": float("nan")}, {"noise_share": 1.5}, {"noise_total": 0.0}):
        with pytest.raises(ValueError, match=next(iter(bad))):
            Tree(SearchConfig(**bad))
    with pytest.raises(ValueError, match="threads"):
        Tree(QUIET, threads=0)
    with pytest.raises(ValueError, match="priors"):
        Tree(QUIET).run(env.sample_game, rows, lambda o, m: Leaves(even(o, m).policy, np.full(len(o), np.nan)), 1)
    with pytest.raises(ValueError, match="value"):
        Tree(QUIET).run(env.sample_game, rows, lambda o, m: Leaves(even(o, m).policy, np.zeros(1)), 1)

    def over(row, seed):
        game = env.sample_game(row, seed)
        while not game.over:
            game.step(int(np.flatnonzero(game.legal_mask())[-1]))
        return game

    with pytest.raises(dominion.GameOverError):
        Tree(QUIET).run(over, rows, even, 1)
