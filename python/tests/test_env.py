import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.policies import Uniform
from possession import OUTPOST, POSSESSED, SCENARIOS, Reach

SEED = 20261216
ROWS_OF = {"random": (None, Uniform), **SCENARIOS}
SHORT_OF = {"random": ROWS_OF["random"], "possession": ROWS_OF["possession"]}


def legal_set(obs: np.ndarray) -> set[int]:
    n = layout.get(obs, "legal_len")
    return set(layout.get(obs, "legal")[:n].tolist())


def run(env: dm.VecEnv, policy, calls: int):
    batch = env.reset()
    yield batch
    for _ in range(calls):
        batch = env.step(policy(batch.obs, batch.mask))
        yield batch


@pytest.mark.parametrize("scenario", ROWS_OF)
def test_every_row_is_the_deciding_player_s_own_observation(scenario):
    """Random kingdoms played uniformly, and the two kingdoms that always hold Possession and
    Outpost, played by a policy that plays them: the second and third reach possessed turns
    (the possessor's rows) and Outpost turns, which the first reaches only by luck."""
    kingdom, policy = ROWS_OF[scenario]
    env = dm.VecEnv(32 if kingdom is None else 16, SEED, kingdom=kingdom)
    n, reach, rows = env.n, Reach(env), 0
    for batch in run(env, policy(1), 300):
        if kingdom is not None:
            reach.see(batch)
        assert batch.obs.dtype == np.int16 and batch.obs.shape == (n, dm.OBS_LEN)
        assert batch.mask.dtype == np.bool_ and batch.mask.shape == (n, dm.ACTIONS)
        assert (layout.get(batch.obs, "version") == dm.ENCODING_VERSION).all()
        assert (layout.get(batch.obs, "viewer") == batch.seat).all()
        assert (layout.get(batch.obs, "actor") == batch.seat).all()
        assert (layout.get(batch.obs, "listed") == 1).all()
        for i in range(n):
            assert set(np.flatnonzero(batch.mask[i]).tolist()) == legal_set(batch.obs[i])
        rows += n
    assert rows == n * 301
    if kingdom is not None:
        reach.need(scenario, 120, 550)


@pytest.mark.parametrize("scenario", SHORT_OF)
def test_a_done_row_carries_the_ended_game_and_shows_the_next(scenario):
    """The result of a game ended in a kingdom with Possession and Outpost is by seat like any
    other: ``ended`` games are counted by what they went through (a possessed turn, an Outpost
    turn), and the test needs some of each."""
    kingdom, policy = ROWS_OF[scenario]
    env = dm.VecEnv(16, SEED, kingdom=kingdom)
    reach, went_through = Reach(env), {}
    previous = env.reset().game.copy()
    ended = ended_through = 0
    for batch in run(env, policy(2), 1500 if kingdom is None else 600):
        if kingdom is not None:
            for game, kind in zip(batch.game.tolist(), reach.see(batch).tolist()):
                went_through.setdefault(game, set()).add(kind)
        done = batch.done
        assert (batch.score[~done] == 0).all() and (batch.outcome[~done] == 0).all()
        assert (batch.ended_game[~done] == 0).all()
        for i in np.flatnonzero(done):
            ended += 1
            ended_through += {OUTPOST, POSSESSED} <= went_through.get(int(batch.ended_game[i]), set())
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
    if kingdom is not None:
        print(f"{scenario}: ended games={ended} that had an Outpost and a possessed turn={ended_through}")
        assert ended > 20 and ended_through > 5, (ended, ended_through)
        reach.need(scenario, 500, 1000)


def supply_of(obs: np.ndarray) -> tuple[list[int], list[int]]:
    return layout.get(obs, "card").tolist(), layout.get(obs, "known")[layout.ZONES.index("supply")].tolist()


@pytest.mark.parametrize("auto_single", [True, False])
def test_a_done_row_gives_the_final_supply_of_the_game_that_ended(auto_single):
    env = dm.VecEnv(8, 5, auto_single=auto_single)
    batch, policy, compared, trashed = env.reset(), Uniform(5), 0, 0
    trash = layout.ZONES.index("trash")
    while compared < 24:
        actions = policy(batch.obs, batch.mask)
        before = [env.debug_true_game(i, 0) for i in range(env.n)]
        batch = env.step(actions, out=batch)
        for i, game in enumerate(before):
            if not batch.done[i]:
                assert (batch.ended_card[i] == -1).all() and not batch.ended_supply[i].any()
                assert not batch.ended_trash[i].any()
                continue
            game.step(int(actions[i]))
            obs = game.observe(0)[0]
            assert (batch.ended_card[i].tolist(), batch.ended_supply[i].tolist()) == supply_of(obs)
            assert batch.ended_trash[i].tolist() == layout.get(obs, "known")[trash].tolist()
            compared, trashed = compared + 1, trashed + int(batch.ended_trash[i].sum())
    assert trashed, "no compared game had a card in the trash"


def test_a_game_cut_at_the_turn_limit_gives_the_supply_of_the_position_it_was_cut_at():
    for seed in range(20):
        cut, going = dm.VecEnv(1, seed, turn_limit=20), dm.VecEnv(1, seed)
        batch, other, policy = cut.reset(), going.reset(), Uniform(seed)
        while not batch.done[0]:
            actions = policy(batch.obs, batch.mask)
            batch, other = cut.step(actions, out=batch), going.step(actions, out=other)
        assert batch.ended_limit[0] and not other.done[0]
        assert (batch.ended_card[0].tolist(), batch.ended_supply[0].tolist()) == supply_of(other.obs[0])


def test_new_games_come_from_the_seed_stream_in_row_order():
    """Game numbers of done rows in random kingdoms, which do not depend on the kind of a turn;
    the done rows of possessed and Outpost turns are in test_a_done_row_carries_the_ended_game_and_shows_the_next[possession]."""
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
    """The seat of agent A comes from the seed and the game number alone, so no turn of any kind
    enters; the first rows are all this reads."""
    seats = [dm.game_seeds(SEED, g)[2] for g in range(1000)]
    assert all(a != b for a, b in zip(seats, seats[1:]))
    assert {dm.game_seeds(s, 0)[2] for s in range(20)} == {0, 1}
    batch = dm.VecEnv(10, SEED).reset()
    assert batch.seat_a.tolist() == seats[:10]
    assert (batch.agent == (batch.seat != batch.seat_a)).all()


@pytest.mark.parametrize("scenario", SHORT_OF)
@pytest.mark.parametrize("auto_single", [True, False])
def test_a_decision_with_one_legal_choice_passes_through(auto_single, scenario):
    kingdom, policy = ROWS_OF[scenario]
    env = dm.VecEnv(16, SEED, auto_single=auto_single, kingdom=kingdom)
    reach, singles = Reach(env), 0
    for batch in run(env, policy(4), 400):
        if kingdom is not None:
            reach.see(batch)
        singles += int((batch.mask.sum(axis=1) == 1).sum())
        assert (batch.mask.sum(axis=1) >= 1).all()
    if not auto_single:
        assert singles > 0, "with auto_single off the forced decisions come back"
    if kingdom is not None:
        reach.need(f"{scenario} auto_single={auto_single}", 250, 650)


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


@pytest.mark.parametrize("scenario", ["fixed", "possession"])
def test_game_seeds_gives_the_chance_seed_second(scenario):
    """``game_seeds(seed, g)`` is ``(kingdom seed, chance seed, seat of agent A)``: a handle of
    the batch's kingdom started from the second value replays game ``g`` row for row. The two
    kingdoms with Possession and Outpost replay games through their possessed and Outpost turns
    (the handle observes as the row's decider, the possessor in a possessed turn)."""
    names, policy = (
        (["Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"], Uniform)
        if scenario == "fixed"
        else SCENARIOS[scenario]
    )
    calls = 40 if scenario == "fixed" else 300
    env = dm.VecEnv(6, SEED, kingdom=names)
    batch, reach = env.reset(), Reach(env)
    handles = [dm.Game(names, dm.game_seeds(SEED, g)[1]) for g in range(6)]
    policy = policy(6)
    for _ in range(calls):
        if scenario != "fixed":
            reach.see(batch)
        for i, h in enumerate(handles):
            assert int(batch.game[i]) == i and not batch.done[i]
            obs, mask = h.observe(int(batch.seat[i]))
            assert (obs == batch.obs[i]).all() and (mask == batch.mask[i]).all()
        actions = policy(batch.obs, batch.mask)
        for i, h in enumerate(handles):
            h.step(int(actions[i]))
        batch = env.step(actions, out=batch)
        if batch.done.any():
            break
    if scenario != "fixed":
        reach.need(scenario, 80, 160)
