import functools
import hashlib
import threading
import time

import numpy as np
import pytest

import dominion as dm
from dominion.policies import BigMoney, Uniform


def never_buy(obs, mask):
    return np.where(mask[:, dm.STOP], dm.STOP, mask.argmax(axis=1))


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


def cells(table: str, label: str) -> list[str]:
    (line,) = [x for x in table.splitlines() if x.startswith(label + " ")]
    return line[len(label) :].split()


def test_the_table_divides_by_the_scored_games_only():
    """Reviewer's case: at turn limit 40 nearly every game is cut off. Win rate and mean points
    are over the games that were scored, which the test counts from the arrays by itself."""
    env = dm.VecEnv(256, 1, turn_limit=40)
    a, b = BigMoney(2), Uniform(3)
    batch = env.reset()
    games = scored = wins = 0
    scored_first = np.zeros(2, np.int64)
    points = np.zeros(2, np.int64)
    while games < 2000:
        batch = env.step(dm.act(batch, a, b), out=batch)
        for i in np.flatnonzero(batch.done):
            if games < 2000:
                games += 1
                if not batch.ended_limit[i]:
                    scored += 1
                    scored_first[int(batch.ended_seat_a[i])] += 1
                    wins += batch.agent_outcome[i, 0] == 1
                    points += batch.agent_score[i]
    tally = dm.play(dm.VecEnv(256, 1, turn_limit=40), BigMoney(2), Uniform(3), 2000)
    assert (tally.games, tally.scored, tally.limited) == (2000, scored, 2000 - scored) and 0 < scored < 100
    table = tally.table(("BigMoney", "Uniform"))
    assert cells(table, "win rate") == [f"{wins / scored:.4f}", f"{(scored - wins) / scored:.4f}"], table
    assert cells(table, "mean points") == [f"{points[0] / scored:.2f}", f"{points[1] / scored:.2f}"], table
    assert cells(table, "ended at the turn limit") == [str(2000 - scored)] * 2
    assert table.splitlines()[0] == f"games 2000, {scored} scored"
    assert cells(table, "scored games going first") == [str(scored_first[0]), str(scored_first[1])], table
    assert sum(scored_first) == scored and sum(tally.first) == 2000, "the row counts scored games, first all"


def test_a_table_of_limited_games_only_prints_no_rate():
    t = dm.Tally()
    for _ in range(3):
        t.add(np.zeros(2, np.int16), np.zeros(2, np.int8), 0, limited=True)
    table = t.table()
    assert cells(table, "win rate") == ["-", "-"] and cells(table, "mean points") == ["-", "-"], table
    assert (t.games, t.scored, t.wins, t.ties, t.points) == (3, 0, [0, 0], 0, [0, 0])
    assert cells(table, "ended at the turn limit") == ["3", "3"]
    assert cells(dm.Tally().table(), "win rate") == ["-", "-"], "no games, no rate"
    t.add(np.array([20, 10], np.int16), np.array([1, -1], np.int8), 0, limited=False)
    table = t.table()
    assert cells(table, "win rate") == ["1.0000", "0.0000"] and cells(table, "mean points") == ["20.00", "10.00"], table
    assert cells(table, "scored games going first") == ["1", "0"] and t.first == [4, 0], table


def test_the_header_of_a_table_with_no_limited_game_names_no_scored_count():
    t = dm.Tally()
    assert t.table().splitlines()[0] == "games 0"
    for seat_a in (0, 1, 0):
        t.add(np.array([30, 20], np.int16), np.array([1, -1], np.int8), seat_a, limited=False)
    table = t.table()
    assert table.splitlines()[0] == "games 3", table
    assert cells(table, "scored games going first") == ["2", "1"] and cells(table, "ended at the turn limit") == ["0", "0"], table
    t.add(np.zeros(2, np.int16), np.zeros(2, np.int8), 1, limited=True)
    assert t.table().splitlines()[0] == "games 4, 3 scored"


def test_limited_is_required_and_keyword_only():
    t = dm.Tally()
    score, outcome = np.array([30, 20], np.int16), np.array([1, -1], np.int8)
    with pytest.raises(TypeError, match="limited"):
        t.add(score, outcome, 0)
    with pytest.raises(TypeError):
        t.add(score, outcome, 0, True)
    assert t.games == 0


def test_play_stops_when_no_game_ends():
    with pytest.raises(RuntimeError, match="no game ended in 50 calls"):
        dm.play(dm.VecEnv(2, 1), never_buy, never_buy, 1, patience=50)


MAX_ROWS = 1 << 16
STEP_TARGET = 0.15
STEP_FLOOR = 0.05


def prepared(n: int) -> tuple[dm.VecEnv, dm.Batch, np.ndarray]:
    """``n`` games after one step, with the answers of the second step ready: the step the
    threaded tests measure. Two calls with the same ``n`` build the same games and answers."""
    env = dm.VecEnv(n, 3)
    batch = env.reset()
    batch = env.step(Uniform(1)(batch.obs, batch.mask), out=batch)
    return env, batch, Uniform(2)(batch.obs, batch.mask).astype(np.uint16)


@functools.cache
def sized_rows(target: float = STEP_TARGET) -> tuple[int, float]:
    """The number of games at which the measured step, the second one, takes ``target`` seconds
    or more on this machine, found by timing that very step on an identical environment, and the
    seconds the engine spent in the step's apply loop. Found once and kept for the session."""
    n = 2048
    while True:
        env, batch, actions = prepared(n)
        before = env.timing()["engine_ns"]
        start = time.perf_counter()
        env.step(actions, out=batch)
        took = time.perf_counter() - start
        if took >= target:
            return n, (env.timing()["engine_ns"] - before) / 1e9
        assert n < MAX_ROWS, f"a step of {MAX_ROWS} games takes {took:.3f} s here, under the target {target} s"
        n *= 2


def sized_step() -> tuple[dm.VecEnv, dm.Batch, np.ndarray, float]:
    """A fresh environment of ``sized_rows`` games, ready for the test to take the sized step,
    and the seconds the engine spends applying the answers in it."""
    n, applying = sized_rows()
    return (*prepared(n), applying)


def digest(batch: dm.Batch) -> str:
    return hashlib.sha256(b"".join(a.tobytes() for a in batch.arrays())).hexdigest()


class Scribbler:
    """A thread that rewrites one array again and again from ``delay`` seconds after ``go()``,
    and records the time its first complete pass ended, so a test can show a write landed while
    a call was running."""

    def __init__(self, write, delay: float):
        self.write, self.delay = write, delay
        self.landed: float | None = None
        self._go, self._stop = threading.Event(), threading.Event()
        self._thread = threading.Thread(target=self._run)

    def _run(self):
        self._go.wait()
        time.sleep(self.delay)
        while not self._stop.is_set():
            self.write()
            if self.landed is None:
                self.landed = time.perf_counter()

    def __enter__(self):
        self._thread.start()
        return self

    def go(self):
        self._go.set()

    def __exit__(self, *exc):
        self._go.set()
        self._stop.set()
        self._thread.join()


def test_step_releases_the_gil():
    """A second Python thread counts ticks while one ``step`` runs. The step is sized by timing
    that same step on an identical environment until it takes ``STEP_TARGET`` seconds, three
    times the floor ``STEP_FLOOR`` the test requires. With the GIL held the thread gets no tick
    until the step ends, so its longest stop equals the step; with the GIL released it stops
    for a small part of it. The test needs the longest stop under half the step."""
    env, batch, actions, _ = sized_step()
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
    assert end - start > STEP_FLOOR, f"a step of {end - start:.3f} s is too short to tell"
    assert longest < (end - start) / 2, f"the other thread stopped for {longest:.3f} s of a {end - start:.3f} s step"


@pytest.mark.parametrize("layer", ["python", "native"])
def test_a_thread_writing_actions_during_a_step_cannot_make_it_apply_what_it_did_not_check(layer):
    """Writing ``actions`` during the call is forbidden. If a thread does it, in the middle of
    the engine's apply loop, the step still applies the answers it checked: it copied them
    first. The scribbler writes a choice no row offers; the step must return, and every array
    must equal that of the same step taken with nobody writing."""
    env, batch, actions, applying = sized_step()
    control_env, control_batch, control_actions = prepared(env.n)
    control_env.step(control_actions, out=control_batch)
    bad = batch.mask.argmin(axis=1).astype(np.uint16)
    assert not batch.mask[np.arange(env.n), bad].any(), "the scribbled answers are all illegal"
    delay = applying / 4
    step = env.step if layer == "python" else lambda a, out: env._env.step(a, *out.arrays())

    def write():
        actions[:] = bad

    with Scribbler(write, delay) as scribbler:
        start = time.perf_counter()
        scribbler.go()
        step(actions, out=batch)
        end = time.perf_counter()
    assert scribbler.landed is not None and start + delay <= scribbler.landed <= end, "a write landed during the step"
    assert (actions == bad).all(), "the caller's array holds what the other thread wrote"
    assert digest(batch) == digest(control_batch), "the step applied the checked answers"
    print(f"{layer}: rows={env.n} step={end - start:.3f}s write landed at +{scribbler.landed - start:.3f}s")


def test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts():
    """Writing the arrays during a step is forbidden; if a thread does it anyway, the answers
    the next step accepts still come from the engine's own legal lists, not from ``obs``. The
    test shows a write landed while the step ran."""
    env, batch, actions, _ = sized_step()
    legal_len = dm.layout.FIELDS["legal_len"].offset

    def write():
        batch.obs[:, legal_len] = 0

    with Scribbler(write, 0.0) as scribbler:
        start = time.perf_counter()
        scribbler.go()
        env.step(actions, out=batch)
        end = time.perf_counter()
    assert scribbler.landed is not None and start <= scribbler.landed <= end, "a write landed during the step"
    scribbled = int((batch.obs[:, legal_len] == 0).sum())
    env.step(batch.mask.argmax(axis=1), out=batch)
    print(f"rows={env.n} step={end - start:.3f}s first pass landed at +{scribbler.landed - start:.3f}s: {scribbled} rows read 0")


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
