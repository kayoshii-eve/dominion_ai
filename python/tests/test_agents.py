import threading
import time

import numpy as np
import pytest

import dominion as dm
from dominion.policies import BigMoney, Uniform


def test_split_and_join_route_each_row_to_its_agent():
    batch = dm.VecEnv(32, 5).reset()
    rows_a, rows_b = dm.split(batch)
    assert sorted(rows_a.tolist() + rows_b.tolist()) == list(range(32))
    assert (batch.seat[rows_a] == batch.seat_a[rows_a]).all()
    assert (batch.seat[rows_b] != batch.seat_a[rows_b]).all()
    actions = dm.join(32, rows_a, np.full(len(rows_a), 1), rows_b, np.full(len(rows_b), 2))
    assert (actions[rows_a] == 1).all() and (actions[rows_b] == 2).all()
    with pytest.raises(ValueError):
        dm.join(32, rows_a, np.zeros(len(rows_a), np.int64), rows_a, np.zeros(len(rows_a), np.int64))


def test_each_policy_sees_only_the_rows_of_its_seat():
    seen = {"a": [], "b": []}

    def watcher(name):
        def policy(obs, mask):
            seen[name].append(obs.copy())
            return Uniform(0)(obs, mask)

        return policy

    batch = dm.VecEnv(16, 9).reset()
    dm.act(batch, watcher("a"), watcher("b"))
    rows_a, rows_b = dm.split(batch)
    assert (seen["a"][0] == batch.obs[rows_a]).all()
    assert (seen["b"][0] == batch.obs[rows_b]).all()


def test_big_money_beats_uniform_and_seats_alternate():
    tally = dm.play(dm.VecEnv(64, 1), BigMoney(1), Uniform(2), 300)
    assert tally.games == 300
    assert tally.wins[0] >= 285, tally.table()
    assert abs(tally.first[0] - tally.first[1]) <= 30, tally.table()


def test_play_stops_when_no_game_ends():
    def never_buy(obs, mask):
        return np.where(mask[:, dm.STOP], dm.STOP, mask.argmax(axis=1))

    with pytest.raises(RuntimeError, match="no game ended in 50 calls"):
        dm.play(dm.VecEnv(2, 1), never_buy, never_buy, 1, patience=50)


def sized_step(target: float) -> tuple[dm.VecEnv, dm.Batch, np.ndarray]:
    """An environment whose next step takes at least ``target`` seconds on this machine."""
    n = 4096
    while True:
        env = dm.VecEnv(n, 3)
        batch = env.reset()
        start = time.perf_counter()
        batch = env.step(Uniform(1)(batch.obs, batch.mask), out=batch)
        if time.perf_counter() - start >= target or n >= 1 << 18:
            return env, batch, Uniform(2)(batch.obs, batch.mask)
        n *= 2


def test_step_releases_the_gil():
    """Another Python thread keeps running through a long step: with the GIL held, its ticks
    would stop for the whole call. The step is sized to take 0.05 s or more."""
    env, batch, actions = sized_step(0.05)
    ticks = []
    stop = threading.Event()

    def count():
        while not stop.is_set():
            ticks.append(time.perf_counter())

    t = threading.Thread(target=count)
    t.start()
    try:
        time.sleep(0.05)
        start = time.perf_counter()
        env.step(actions, out=batch)
        end = time.perf_counter()
    finally:
        stop.set()
        t.join()
    during = np.array([x for x in ticks if start <= x <= end] + [end])
    longest = np.diff(np.concatenate([[start], during])).max()
    print(f"gil rows={env.n} step={end - start:.3f}s longest_stop={longest:.4f}s")
    assert end - start > 0.02, f"a step of {end - start:.3f} s is too short to tell"
    assert longest < (end - start) / 2, f"the other thread stopped for {longest:.3f} s of a {end - start:.3f} s step"


def test_act_can_pass_each_policy_its_rows_and_game_numbers():
    batch = dm.VecEnv(24, 8).reset()
    calls = {}

    def recorder(name):
        def policy(obs, mask, rows, games):
            calls[name] = (obs.copy(), rows.copy(), games.copy())
            return mask.argmax(axis=1)

        return policy

    actions = dm.act(batch, recorder("a"), recorder("b"), with_ids=True)
    rows_a, rows_b = dm.split(batch)
    for name, rows in (("a", rows_a), ("b", rows_b)):
        obs, got_rows, games = calls[name]
        assert (got_rows == rows).all() and (games == batch.game[rows]).all() and (obs == batch.obs[rows]).all()
    assert (actions == batch.mask.argmax(axis=1)).all()


def test_the_per_agent_result_follows_each_agent_across_seats():
    env = dm.VecEnv(32, 2)
    a, b = BigMoney(3), Uniform(4)
    batch = env.reset()
    ended = 0
    while ended < 60:
        batch = env.step(dm.act(batch, a, b), out=batch)
        for i in np.flatnonzero(batch.done):
            ended += 1
            seat_a = int(batch.ended_seat_a[i])
            assert tuple(batch.agent_outcome[i]) == (batch.outcome[i, seat_a], batch.outcome[i, 1 - seat_a])
            assert tuple(batch.agent_score[i]) == (batch.score[i, seat_a], batch.score[i, 1 - seat_a])
            assert batch.agent_outcome[i, 0] == 1, "money-buying agent A wins from either seat"
    assert (batch.agent_outcome[~batch.done] == 0).all()
    assert batch.agent_outcome.dtype == np.int8 and batch.agent_score.dtype == np.int16


def test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts():
    """Writing the arrays during a step is forbidden; if a thread does it anyway, the answers
    the next step accepts still come from the engine's own legal lists, not from ``obs``."""
    env, batch, actions = sized_step(0.05)
    legal_len = dm.layout.FIELDS["legal_len"].offset
    stop = threading.Event()

    def scribble():
        while not stop.is_set():
            batch.obs[:, legal_len] = 0

    t = threading.Thread(target=scribble)
    t.start()
    try:
        env.step(actions, out=batch)
    finally:
        stop.set()
        t.join()
    scribbled = int((batch.obs[:, legal_len] == 0).sum())
    env.step(batch.mask.argmax(axis=1), out=batch)
    print(f"rows whose legal_len another thread overwrote during the step: {scribbled} of {env.n}")
    assert scribbled > 0
