import array
import functools
import hashlib
import threading
import time

import numpy as np
import pytest

import dominion as dm
from dominion import solitaire
from dominion.policies import BigMoney, Uniform


def never_buy(obs, mask):
    return np.where(mask[:, dm.STOP], dm.STOP, mask.argmax(axis=1))


def test_split_and_join_route_each_row_to_its_agent():
    """The first rows of 32 random games, all of turn 1. Rows of possessed and Outpost turns:
    test_possession.py::test_act_split_and_join_give_every_row_to_the_agent_that_decides_it."""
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
    """One call of `act` on the first rows of random games. Rows of possessed and Outpost turns:
    test_possession.py::test_act_split_and_join_give_every_row_to_the_agent_that_decides_it."""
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
    """Results and seats of 300 games in random kingdoms, no Possession or Outpost played on
    purpose (Outpost rows by chance: not counted). Results of games with possessed and Outpost
    turns: test_possession.py::
    test_play_tallies_games_with_possessed_turns_as_an_independent_count_of_the_arrays."""
    tally = dm.play(dm.VecEnv(64, 1), BigMoney(1), Uniform(2), 300)
    assert tally.games == 300
    assert tally.wins[0] >= 285, tally.table()
    assert abs(tally.first[0] - tally.first[1]) <= 30, tally.table()


def cells(table: str, label: str) -> list[str]:
    (line,) = [x for x in table.splitlines() if x.startswith(label + " ")]
    return line[len(label) :].split()


def test_the_table_divides_by_the_scored_games_only():
    """Reviewer's case: at turn limit 40 nearly every game is cut off. Win rate and mean points
    are over the games that were scored, which the test counts from the arrays by itself.
    A named kingdom, so that the few games scored do not depend on which cards setup accepts; it
    has no extra turns. The tally of games with them is in test_possession.py.
    """
    kingdom = solitaire.SETS["First Game"]
    env = dm.VecEnv(256, 1, turn_limit=40, kingdom=kingdom)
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
    tally = dm.play(dm.VecEnv(256, 1, turn_limit=40, kingdom=kingdom), BigMoney(2), Uniform(3), 2000)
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


MAX_ROWS = 1 << 15  # one of the tests held over 7 GB at twice this
STEP_TARGET = 0.15
STEP_FLOOR = 0.05
WINDOW_FLOOR = 0.02
GIL_ATTEMPTS = 10
GIL_BLANKS = 4
OBS_PASSES = 60

# The tests below run a second thread against a running ``step``. Each decides from what it
# measured in that very run, and has three ends. It passes only when it saw the situation it
# tests and the code behaved. It fails only when it saw the situation and the code misbehaved.
# It skips, printing what it measured, when the machine did not give it the situation (a stalled
# process, a thread that never ran, a step too short to tell). It never passes without the
# situation, and it never fails for want of it.


def prepared(n: int) -> tuple[dm.VecEnv, dm.Batch, np.ndarray]:
    """``n`` games after one step, with the answers of the second step ready: the step the
    threaded tests measure. Two calls with the same ``n`` build the same games and answers."""
    env = dm.VecEnv(n, 3)
    batch = env.reset()
    batch = env.step(Uniform(1)(batch.obs, batch.mask), out=batch)
    return env, batch, Uniform(2)(batch.obs, batch.mask).astype(np.uint16)


def native_seconds(env: dm.VecEnv, before: dict[str, int], *keys: str) -> float:
    """Seconds the engine itself counted in ``keys`` since ``before``, from ``env.timing()``:
    time spent inside the native call, with the GIL released, whatever the other threads did."""
    after = env.timing()
    return sum(after[k] - before[k] for k in keys) / 1e9


STEP_PARTS = ("engine_ns", "start_ns", "write_ns")


@functools.cache
def sized_rows(target: float = STEP_TARGET) -> tuple[int, float, float]:
    """The number of games at which a step takes ``target`` seconds or more on this machine,
    the seconds the engine spent applying the answers in such a step, and the seconds the step
    took. Each size is judged by the median of three timed steps of one environment, so a stall
    in one of them does not size the tests. At ``MAX_ROWS`` games the sizing stops with what it
    measured, which a fast machine finds under the target; the tests judge the floor."""
    n = 2048
    while True:
        env, batch, actions = prepared(n)
        took, applying = [], []
        for k in range(3):
            before = env.timing()
            start = time.perf_counter()
            env.step(actions, out=batch)
            took.append(time.perf_counter() - start)
            applying.append(native_seconds(env, before, "engine_ns"))
            actions = Uniform(10 + k)(batch.obs, batch.mask).astype(np.uint16)
        step, apply_loop = float(np.median(took)), float(np.median(applying))
        if step >= target or n >= MAX_ROWS:
            return n, apply_loop, step
        n *= 2


def sized_step() -> tuple[dm.VecEnv, dm.Batch, np.ndarray, float]:
    """A fresh environment of ``sized_rows`` games, ready for the test to take the sized step,
    and the seconds the engine spends applying the answers in it. Skips when the machine runs
    even the largest environment's step in under ``STEP_FLOOR``: it is too fast to tell."""
    n, applying, step = sized_rows()
    if step < STEP_FLOOR:
        pytest.skip(f"a step of {n} games takes {step:.4f} s here, under the floor {STEP_FLOOR} s")
    return (*prepared(n), applying)


def digest(batch: dm.Batch) -> str:
    return hashlib.sha256(b"".join(a.tobytes() for a in batch.arrays())).hexdigest()


class Scribbler:
    """A thread that rewrites one array again and again from ``delay`` seconds after ``go()``.
    It records the time before its first write (``began``) and the time after each complete pass
    (``ends``), so a test can show from what it measured whether a write landed in the part of a
    call that matters. ``landed`` is the end of the first complete pass."""

    def __init__(self, write, delay: float):
        self.write, self.delay = write, delay
        self.began: float | None = None
        self.ends: list[float] = []
        self._go, self._stop = threading.Event(), threading.Event()
        self._thread = threading.Thread(target=self._run)

    @property
    def landed(self) -> float | None:
        return self.ends[0] if self.ends else None

    def _run(self):
        self._go.wait()
        time.sleep(self.delay)
        self.began = time.perf_counter()
        while not self._stop.is_set():
            self.write()
            self.ends.append(time.perf_counter())

    def __enter__(self):
        self._thread.start()
        return self

    def go(self):
        self._go.set()

    def __exit__(self, *exc):
        self._go.set()
        self._stop.set()
        self._thread.join()


class Ticker:
    """A thread that records the time again and again. Every record needs the GIL, so a record
    made while another thread sits in a native call proves that call let go of the GIL."""

    def __init__(self):
        self.ticks = array.array("d")
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._run)

    def _run(self):
        ticks = self.ticks
        while not self._stop.is_set():
            ticks.append(time.perf_counter())

    def __enter__(self):
        self._thread.start()
        return self

    def __exit__(self, *exc):
        self._stop.set()
        self._thread.join()

    def in_both_halves(self, lo: float, hi: float) -> tuple[int, int]:
        """The ticks in the first and in the second half of ``[lo, hi]``."""
        ticks, mid = np.frombuffer(self.ticks, dtype=np.float64), (lo + hi) / 2
        return int(((ticks >= lo) & (ticks < mid)).sum()), int(((ticks >= mid) & (ticks <= hi)).sum())


def gil_attempt(env: dm.VecEnv, batch: dm.Batch, actions: np.ndarray) -> dict:
    """One step with a ticker beside it, then the same ticker while this thread only sleeps (the
    control). The native call is the engine's own time in the step, ``native``. It lies inside
    ``[start, end]``, so the window from ``start + slack`` to ``end - slack``, with ``slack`` the
    time outside the native part, lies inside the native call whatever the main thread did
    before it and after it. A tick in each half of that window cannot come from code that kept
    the GIL. The control asks whether the ticker would have run in a window of that width."""
    with Ticker() as ticker:
        time.sleep(0.02)
        before = env.timing()
        start = time.perf_counter()
        env.step(actions, out=batch)
        end = time.perf_counter()
        native = native_seconds(env, before, *STEP_PARTS)
        time.sleep(end - start)
    wall, slack = end - start, end - start - native
    lo, hi = start + slack, end - slack
    result = {"wall": wall, "native": native, "slack": slack, "width": hi - lo}
    if hi - lo < WINDOW_FLOOR:
        return result | {"kind": "short"}
    result["ticks"] = ticker.in_both_halves(lo, hi)
    result["control"] = ticker.in_both_halves(end + slack, end + slack + (hi - lo))
    if min(result["ticks"]) > 0:
        return result | {"kind": "ticked"}
    return result | {"kind": "blank" if min(result["control"]) > 0 else "starved"}


def test_step_releases_the_gil():
    """A second Python thread records ticks while one ``step`` runs. The window of the call that
    certainly lies inside the engine's own time is cut from the step's wall interval by the
    seconds the call spent outside it (``gil_attempt``). Ticks in each half of that window prove
    the GIL was released: the test passes at the first such step. Code that keeps the GIL gives
    no tick there however the threads are scheduled, so a step with none, while the same thread
    ticked in the same width of time after the step, is a blank; ``GIL_BLANKS`` blanks and no
    passing step fail the test. A step too short in that window, or a ticker the machine did not
    run, count for nothing; with too few counted steps the test skips and prints what it saw."""
    env, batch, actions, _ = sized_step()
    seen = []
    for attempt in range(GIL_ATTEMPTS):
        r = gil_attempt(env, batch, actions)
        seen.append(r)
        print(
            f"gil rows={env.n} attempt={attempt} {r['kind']} step={r['wall']:.3f}s native={r['native']:.3f}s "
            f"window={r['width']:.3f}s ticks(halves)={r.get('ticks')} control(halves)={r.get('control')}"
        )
        if r["kind"] == "ticked":
            return
        if sum(x["kind"] == "blank" for x in seen) == GIL_BLANKS:
            raise AssertionError(
                f"{GIL_BLANKS} steps showed no tick of the other thread in a window of the call that lies "
                f"inside the native part, while it ticked in the same width of time after each: step keeps the GIL"
            )
        actions = Uniform(20 + attempt)(batch.obs, batch.mask).astype(np.uint16)
    kinds = [x["kind"] for x in seen]
    pytest.skip(f"no step decided in {GIL_ATTEMPTS} attempts: {kinds}, widest window {max(x['width'] for x in seen):.3f} s")


def write_window(env: dm.VecEnv, batch: dm.Batch, actions: np.ndarray, scribbler: Scribbler, step) -> dict:
    """Takes one step beside a running scribbler and returns what the test needs to judge it:
    when the call started and ended, the engine's seconds applying the answers and writing the
    rows, and the error ``IllegalActionError`` the step raised, if it did."""
    before = env.timing()
    scribbler.go()
    start = time.perf_counter()
    refused = None
    try:
        step(actions, out=batch)
    except dm.IllegalActionError as e:
        refused = e
    end = time.perf_counter()
    return {
        "start": start,
        "end": end,
        "refused": refused,
        "applying": native_seconds(env, before, "engine_ns"),
        "writing": native_seconds(env, before, "start_ns", "write_ns"),
    }


@pytest.mark.parametrize("layer", ["python", "native"])
def test_a_thread_writing_actions_during_a_step_cannot_make_it_apply_what_it_did_not_check(layer):
    """Writing ``actions`` during the call is forbidden. If a thread does it, in the middle of
    the engine's apply loop, the step still applies the answers it checked: it copied them
    first. The scribbler writes a choice no row offers. Two things can happen, and the test judges
    each from what it measured. The write lands before the copy is made: the step refuses the
    torn answers with ``IllegalActionError`` (proof of a write that began before the call
    ended), and the test skips, because the write did not land in the part of the call that it
    tests. Or the step returns: then the write is conclusive only if its first complete pass
    ended before the apply loop could have ended (``start`` plus the engine's own apply seconds),
    so the last row was applied after it; code that read the caller's array again would then have
    applied the scribbled answer to that row and panicked. A later write skips with its time.
    Where it counts, every array must equal that of the same step taken with nobody writing."""
    env, batch, actions, applying = sized_step()
    control_env, control_batch, control_actions = prepared(env.n)
    control_env.step(control_actions, out=control_batch)
    bad = batch.mask.argmin(axis=1).astype(np.uint16)
    assert not batch.mask[np.arange(env.n), bad].any(), "the scribbled answers are all illegal"
    step = env.step if layer == "python" else lambda a, out: env._env.step(a, *out.arrays())

    def write():
        actions[:] = bad

    with Scribbler(write, applying / 4) as scribbler:
        r = write_window(env, batch, actions, scribbler, step)
    start, end, landed = r["start"], r["end"], scribbler.landed
    where = f"{layer}: rows={env.n} step={end - start:.3f}s applying={r['applying']:.3f}s"
    if r["refused"] is not None:
        assert scribbler.began is not None and scribbler.began <= end, f"{where}: refused legal answers: {r['refused']}"
        pytest.skip(f"{where}: the write began at {scribbler.began - start:+.4f} s, before the copy was made, and the step refused it")
    if landed is None or landed > start + r["applying"]:
        when = "never" if landed is None else f"at {landed - start:+.4f} s"
        pytest.skip(f"{where}: the first complete write landed {when}, after the apply loop could have ended")
    assert (actions == bad).all(), "the caller's array holds what the other thread wrote"
    assert digest(batch) == digest(control_batch), "the step applied the checked answers"
    print(f"{where} write landed at +{landed - start:.3f}s")


def test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts():
    """Writing the arrays during a step is forbidden; if a thread does it anyway, the answers
    the next step accepts still come from the engine's own legal lists, not from ``obs``. Code
    that read a row's legal list back from ``obs`` right after writing it would be wrong only if
    a write hit that cell in between, so the test needs many complete passes of the scribbler
    inside the engine's row-writing phase. That phase certainly covers the time from ``end``
    minus the engine's writing seconds to ``start`` plus its apply and writing seconds; the test
    counts the scribbler's complete passes there, and skips, printing the count, with fewer
    than ``OBS_PASSES``. It proves a scribbler that wrote throughout that phase did not change
    the next step's answers. It does not prove a write in every instant of it, which no test can."""
    env, batch, actions, _ = sized_step()
    legal_len = dm.layout.FIELDS["legal_len"].offset

    def write():
        batch.obs[:, legal_len] = 0

    with Scribbler(write, 0.0) as scribbler:
        r = write_window(env, batch, actions, scribbler, env.step)
    start, end = r["start"], r["end"]
    assert r["refused"] is None, f"the step refused its own answers: {r['refused']}"
    lo, hi = end - r["writing"], start + r["applying"] + r["writing"]
    ends = np.array(scribbler.ends)
    passes = max(int(((ends >= lo) & (ends <= hi)).sum()) - 1, 0)
    where = f"rows={env.n} step={end - start:.3f}s writing={r['writing']:.3f}s"
    if passes < OBS_PASSES:
        pytest.skip(f"{where}: {passes} complete passes of the scribbler in the rows' writing phase, under {OBS_PASSES}")
    scribbled = int((batch.obs[:, legal_len] == 0).sum())
    env.step(batch.mask.argmax(axis=1), out=batch)
    print(f"{where} passes={passes}: {scribbled} rows read 0")


def test_act_can_pass_each_policy_its_rows_and_game_numbers():
    """One call of `act(with_ids=True)` on the first rows of random games. Rows of possessed and
    Outpost turns with ids:
    test_possession.py::test_act_split_and_join_give_every_row_to_the_agent_that_decides_it."""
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
    """Results by agent in random kingdoms against Uniform, 60 games. Results by agent in games
    with possessed and Outpost turns: test_possession.py::
    test_a_game_with_possessed_turns_pays_each_agent_by_its_seat_not_by_who_decided_last."""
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
