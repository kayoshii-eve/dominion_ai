import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.policies import Uniform

SEED = 20261216


def legal_set(obs: np.ndarray) -> set[int]:
    n = layout.get(obs, "legal_len")
    return set(layout.get(obs, "legal")[:n].tolist())


def run(env: dm.VecEnv, policy, calls: int):
    batch = env.reset()
    yield batch
    for _ in range(calls):
        batch = env.step(policy(batch.obs, batch.mask))
        yield batch


def test_every_row_is_the_deciding_player_s_own_observation():
    rows = 0
    for batch in run(dm.VecEnv(32, SEED), Uniform(1), 300):
        assert batch.obs.dtype == np.int16 and batch.obs.shape == (32, dm.OBS_LEN)
        assert batch.mask.dtype == np.bool_ and batch.mask.shape == (32, dm.ACTIONS)
        assert (layout.get(batch.obs, "version") == dm.ENCODING_VERSION).all()
        assert (layout.get(batch.obs, "viewer") == batch.seat).all()
        assert (layout.get(batch.obs, "actor") == batch.seat).all()
        assert (layout.get(batch.obs, "listed") == 1).all()
        for i in range(32):
            assert set(np.flatnonzero(batch.mask[i]).tolist()) == legal_set(batch.obs[i])
        rows += 32
    assert rows == 32 * 301


def test_a_done_row_carries_the_ended_game_and_shows_the_next():
    env = dm.VecEnv(16, SEED)
    previous = env.reset().game.copy()
    ended = 0
    for batch in run(env, Uniform(2), 1500):
        done = batch.done
        assert (batch.score[~done] == 0).all() and (batch.outcome[~done] == 0).all()
        assert (batch.ended_game[~done] == 0).all()
        for i in np.flatnonzero(done):
            ended += 1
            assert batch.ended_game[i] == previous[i]
            assert batch.game[i] > batch.ended_game[i]
            assert dm.game_seeds(SEED, int(batch.ended_game[i]))[2] == batch.ended_seat_a[i]
            o = tuple(batch.outcome[i])
            assert o in {(1, -1), (-1, 1), (0, 0)}
            s0, s1 = batch.score[i]
            if s0 != s1:
                assert o == ((1, -1) if s0 > s1 else (-1, 1)), "more points wins"
            else:
                assert o in {(0, 0), (-1, 1)}, "equal points: the second player has no more turns, so never loses"
        assert (batch.game[~done] == previous[~done]).all()
        previous = batch.game.copy()
    assert ended > 20


def test_new_games_come_from_the_seed_stream_in_row_order():
    env = dm.VecEnv(8, SEED)
    batch = env.reset()
    assert batch.game.tolist() == list(range(8))
    seen = set(range(8))
    next_game = 8
    for batch in run(env, Uniform(3), 2000):
        for i in np.flatnonzero(batch.done):
            assert batch.game[i] == next_game
            seen.add(int(batch.game[i]))
            next_game += 1
    assert next_game > 20


def test_agent_a_takes_alternate_seats_from_the_seed():
    seats = [dm.game_seeds(SEED, g)[2] for g in range(1000)]
    assert all(a != b for a, b in zip(seats, seats[1:]))
    assert {dm.game_seeds(s, 0)[2] for s in range(20)} == {0, 1}
    batch = dm.VecEnv(10, SEED).reset()
    assert batch.seat_a.tolist() == seats[:10]
    assert (batch.agent == (batch.seat != batch.seat_a)).all()


@pytest.mark.parametrize("auto_single", [True, False])
def test_a_decision_with_one_legal_choice_passes_through(auto_single):
    singles = 0
    for batch in run(dm.VecEnv(16, SEED, auto_single=auto_single), Uniform(4), 400):
        singles += int((batch.mask.sum(axis=1) == 1).sum())
        assert (batch.mask.sum(axis=1) >= 1).all()
    if not auto_single:
        assert singles > 0, "with auto_single off the forced decisions come back"


def test_a_fixed_kingdom_is_every_game_s_kingdom():
    names = ["Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"]
    want = sorted([dm.card_number(n) for n in names + ["Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse"]])
    batch = dm.VecEnv(6, SEED, kingdom=names).reset()
    for i in range(6):
        k = layout.get(batch.obs[i], "kinds")
        assert layout.get(batch.obs[i], "card")[:k].tolist() == want
    assert set(dm.kingdom_cards()) >= set(names)


def test_out_reuses_the_arrays():
    env = dm.VecEnv(4, SEED)
    out = dm.Batch.empty(4)
    batch = env.reset(out=out)
    assert batch is out
    obs = out.obs
    batch = env.step(Uniform(5)(batch.obs, batch.mask), out=out)
    assert batch.obs is obs


def test_game_seeds_gives_the_chance_seed_second():
    """``game_seeds(seed, g)`` is ``(kingdom seed, chance seed, seat of agent A)``: a handle of
    the batch's kingdom started from the second value replays game ``g`` row for row."""
    names = ["Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"]
    env = dm.VecEnv(6, SEED, kingdom=names)
    batch = env.reset()
    handles = [dm.Game(names, dm.game_seeds(SEED, g)[1]) for g in range(6)]
    policy = Uniform(6)
    for _ in range(40):
        for i, h in enumerate(handles):
            assert int(batch.game[i]) == i and not batch.done[i]
            obs, mask = h.observe(int(batch.seat[i]))
            assert (obs == batch.obs[i]).all() and (mask == batch.mask[i]).all()
        actions = policy(batch.obs, batch.mask)
        for i, h in enumerate(handles):
            h.step(int(actions[i]))
        batch = env.step(actions, out=batch)
