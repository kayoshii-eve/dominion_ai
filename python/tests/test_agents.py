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


def test_step_releases_the_gil():
    """Another Python thread keeps running through a long step: with the GIL held, its ticks
    would stop for the whole call."""
    env = dm.VecEnv(8192, 3)
    batch = env.reset()
    actions = Uniform(1)(batch.obs, batch.mask)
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
    assert end - start > 0.02, f"a step of {end - start:.3f} s is too short to tell"
    assert longest < (end - start) / 2, f"the other thread stopped for {longest:.3f} s of a {end - start:.3f} s step"
