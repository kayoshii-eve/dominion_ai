"""The kingdoms a batch draws from, and positions put into its rows (``VecEnv.place``)."""

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.policies import BigMoney, Uniform

SEED = 20261223
FIRST = ["Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"]
SECOND = ["Artisan", "Bandit", "Bureaucrat", "Chapel", "Festival", "Gardens", "Sentry", "Throne Room", "Witch", "Poacher"]
HELD_OUT = ["Artisan", "Bandit", "Bureaucrat", "Chapel", "Festival", "Gardens", "Sentry", "Throne Room", "Witch", "Library"]


def kingdoms_of(obs):
    """The kingdom cards of each row's game, read from the row's own card slots."""
    pool = {dm.card_number(c) for c in dm.kingdom_cards()}
    return [frozenset(pool & set(row.tolist())) for row in layout.get(obs, "card")]


def numbers(kingdom):
    return frozenset(dm.card_number(c) for c in kingdom)


def test_every_game_s_kingdom_is_one_of_the_list_and_each_comes_up():
    """Games of a list of two, through many ends: the third kingdom, one card away from the second,
    is never drawn. The turn limit makes the games short."""
    env = dm.VecEnv(64, SEED, kingdoms=[FIRST, SECOND], turn_limit=4)
    policy, batch = Uniform(1), env.reset()
    drawn = dict.fromkeys(kingdoms_of(batch.obs), 0)
    games = 0
    while games < 3000:
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
        new = kingdoms_of(batch.obs[batch.done])
        games += len(new)
        for k in new:
            drawn[k] = drawn.get(k, 0) + 1
    assert set(drawn) == {numbers(FIRST), numbers(SECOND)} and numbers(HELD_OUT) not in drawn
    assert min(drawn.values()) > 0.45 * games, drawn


def test_a_list_of_kingdoms_is_checked_when_the_environment_is_built():
    with pytest.raises(ValueError, match="list is empty"):
        dm.VecEnv(2, SEED, kingdoms=[])
    with pytest.raises(ValueError, match=r"kingdoms\[1\]: .*no card named 'Vilage'"):
        dm.VecEnv(2, SEED, kingdoms=[FIRST, ["Vilage", *FIRST[1:]]])
    with pytest.raises(ValueError, match=r"kingdoms\[0\]: .*not ten"):
        dm.VecEnv(2, SEED, kingdoms=[FIRST[:9]])
    with pytest.raises(ValueError, match="not both"):
        dm.VecEnv(2, SEED, kingdom=FIRST, kingdoms=[FIRST])


def positions(kingdom, count, seed):
    """Handles on ``count`` positions met by Big Money against Uniform, each from another game."""
    env = dm.VecEnv(count, seed, kingdom=kingdom)
    a, b, rng = BigMoney(seed), Uniform(seed + 1), np.random.default_rng(seed)
    batch, at = env.reset(), rng.integers(1, 150, count)
    games = [env.debug_true_game(i, 0) for i in range(count)]
    for call in range(1, 150):
        batch = env.step(dm.act(batch, a, b), out=batch)
        for i in np.flatnonzero(at == call):
            games[i] = env.debug_true_game(int(i), 0)
    return games


@pytest.mark.parametrize("kingdom", [FIRST, SECOND], ids=["first", "second"])
def test_a_placed_position_has_its_source_s_row_and_plays_as_its_deal_does(kingdom):
    """Forty positions, each placed under two seeds. The row is the deciding player's observation of
    the source, byte for byte, under both; the opponent's view differs for some of them; and each
    placed game then goes on step for step as ``determinize`` with its seed does."""
    sources = positions(kingdom, 40, SEED)
    actors = [g.decision[0] for g in sources]
    env = dm.VecEnv(80, SEED, kingdom=kingdom)
    seeds = np.arange(80)
    batch = env.place(np.arange(80), sources + sources, seeds, env.reset())
    for i in range(80):
        obs, mask = sources[i % 40].observe(actors[i % 40])
        assert (batch.obs[i] == obs).all() and (batch.mask[i] == mask).all()
        assert batch.seat[i] == actors[i % 40]
    others = [env.debug_true_game(i, 0).observe(1 - actors[i % 40])[0] for i in range(80)]
    differ = sum((others[i] != others[i + 40]).any() for i in range(40))
    assert differ > 20, f"{differ} of 40 positions deal the opponent another hand under another seed"

    alone = [g.determinize(actors[i % 40], i) for i, g in enumerate(sources + sources)]
    policy, playing = Uniform(3), np.ones(80, bool)
    for _ in range(300):
        actions = policy(batch.obs, batch.mask)
        batch = env.step(actions, out=batch)
        for i in np.flatnonzero(playing):
            alone[i].step(int(actions[i]))
            assert alone[i].over == batch.done[i]
            if batch.done[i]:
                assert alone[i].result[:2] == (tuple(batch.score[i]), tuple(batch.outcome[i]))
                assert batch.ended_game[i] == dm.FIRST_PLACED_GAME + i
                assert batch.game[i] < dm.FIRST_PLACED_GAME, "the seed stream's next game follows"
                playing[i] = False
            else:
                assert (alone[i].observe(int(batch.seat[i]))[0] == batch.obs[i]).all()
    assert not playing.all(), "some placed game ends"


def test_the_other_rows_keep_every_byte_and_play_on_as_before():
    (source,) = positions(FIRST, 1, SEED)
    env, plain = (dm.VecEnv(6, SEED) for _ in range(2))
    batch, want = env.reset(), plain.reset()
    env.place([1, 4], [source, source], [5, 6], batch)
    others = [0, 2, 3, 5]
    for a, b in zip(batch.arrays(), want.arrays()):
        assert a[others].tobytes() == b[others].tobytes()
    assert batch.game[[1, 4]].tolist() == [dm.FIRST_PLACED_GAME, dm.FIRST_PLACED_GAME + 1]
    policy = BigMoney(1)
    for _ in range(30):
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
        want = plain.step(policy(want.obs, want.mask), out=want)
        assert not batch.done.any() and not want.done.any()
        assert batch.obs[others].tobytes() == want.obs[others].tobytes()


def test_a_place_that_is_refused_changes_nothing():
    (source,) = positions(FIRST, 1, SEED)
    over = dm.Game(FIRST, 1, turn_limit=1)
    while not over.over:
        over.step(int(over.legal_mask().argmax()))
    env = dm.VecEnv(3, SEED, turn_limit=20)
    with pytest.raises(RuntimeError, match="reset"):
        env.place([0], [source], [1], dm.Batch.empty(3))
    batch = env.reset()
    before = [a.tobytes() for a in batch.arrays()]
    late = dm.Game(FIRST, 1)
    while late.decision is not None and layout.get(late.observe(0)[0], "turn_number") <= 20:
        late.step(dm.STOP if late.legal_mask()[dm.STOP] else int(late.legal_mask().argmax()))
    fresh = dm.Game(FIRST, 1)
    for rows, games, seeds, error, text in [
        ([3], [fresh], [1], ValueError, "row 3: no such row"),
        ([-1], [fresh], [1], ValueError, "below 0"),
        ([0, 0], [fresh, fresh], [1, 2], ValueError, "row 0: named twice"),
        ([0, 1], [fresh], [1, 2], ValueError, "2 rows, 1 games and 2 seeds"),
        ([0.5], [fresh], [1], TypeError, "integers"),
        ([0], [fresh], [2**64], ValueError, r"above 2\*\*64 - 1"),
        ([[0]], [fresh], [1], ValueError, "one dimension"),
        ([0], [over], [1], dm.GameOverError, "turn limit 1"),
        ([0], [late], [1], ValueError, "past the turn limit"),
        ([0], [dm.Game(FIRST, 1, auto_single=False)], [1], ValueError, "auto_single"),
    ]:
        with pytest.raises(error, match=text):
            env.place(rows, games, seeds, batch)
        assert [a.tobytes() for a in batch.arrays()] == before, text
    assert env.place([], [], [], batch) is batch
    assert [a.tobytes() for a in batch.arrays()] == before
    env.place([0, 1], [fresh, fresh], [5, 2**64 - 1], batch)  # NumPy alone makes floats of these
    env.step(batch.mask.argmax(axis=1), out=batch)
