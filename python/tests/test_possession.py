"""Possessed and Outpost turns through the per-agent bookkeeping: in a possessed turn the
possessor decides, so its rows, its answers and its transitions belong to the possessor."""

import numpy as np

import dominion as dm
from dominion import layout
from possession import KINGDOM, Possessor, possessed


def test_split_and_act_give_a_possessed_turn_s_rows_to_the_possessor():
    env = dm.VecEnv(32, 11, kingdom=KINGDOM)
    seen = {"a": [], "b": []}

    def recording(name, policy):
        def answer(obs, mask):
            seen[name].append(obs.copy())
            return policy(obs, mask)

        return answer

    a, b = recording("a", Possessor(1)), recording("b", Possessor(2))
    batch = env.reset()
    shown = 0
    for _ in range(1500):
        rows_a, rows_b = dm.split(batch)
        viewer = layout.get(batch.obs, "viewer")
        assert (viewer == layout.get(batch.obs, "actor")).all() and (viewer == batch.seat).all()
        assert (viewer[rows_a] == batch.seat_a[rows_a]).all() and (viewer[rows_b] != batch.seat_a[rows_b]).all()
        shown += int(possessed(batch.obs).sum())
        batch = env.step(dm.act(batch, a, b), out=batch)
    by_agent = {k: int(sum(possessed(o).sum() for o in v)) for k, v in seen.items()}
    print(f"possessed rows shown={shown} answered by agent={by_agent}")
    assert by_agent["a"] > 0 and by_agent["b"] > 0 and sum(by_agent.values()) == shown


def test_play_and_tally_count_games_with_possessed_turns_by_seat_and_result():
    env = dm.VecEnv(32, 12, kingdom=KINGDOM)
    tally = dm.play(env, Possessor(3), Possessor(4), 200)
    assert tally.games == 200 and tally.limited == 0
    assert tally.wins[0] + tally.wins[1] + tally.ties == 200
    assert sum(tally.scored_first) == 200 and tally.first == tally.scored_first


def test_a_game_with_possessed_turns_pays_each_agent_by_its_seat_not_by_who_decided_last():
    env = dm.VecEnv(16, 13, kingdom=KINGDOM)
    a, b = Possessor(5), Possessor(6)
    batch = env.reset()
    possessed_games, checked = set(), 0
    for _ in range(3000):
        for i in np.flatnonzero(possessed(batch.obs)):
            possessed_games.add(int(batch.game[i]))
        batch = env.step(dm.act(batch, a, b), out=batch)
        for i in np.flatnonzero(batch.done & ~batch.ended_limit):
            if int(batch.ended_game[i]) in possessed_games:
                seat_a = int(batch.ended_seat_a[i])
                assert (batch.agent_outcome[i] == batch.outcome[i, [seat_a, 1 - seat_a]]).all()
                assert batch.outcome[i].sum() == 0
                checked += 1
    assert checked > 10, checked
