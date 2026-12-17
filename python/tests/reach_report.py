"""A pytest plugin that reports, per test, how many rows of each kind of turn the test was shown.

Not a test. Run it beside the tests, from ``python/``:

    PYTHONPATH=tests uv run --locked pytest -q -p reach_report -p no:cacheprovider \
        --deselect tests/test_agents.py::test_step_releases_the_gil

The GIL test is deselected, as in the design document's command: it times a step, and the
plugin wraps every step.

It prints one line per test that was shown a row or looked at an observation: ``rows`` are the
rows every ``VecEnv.reset`` and ``VecEnv.step`` returned to the test, ``observes`` the calls of
``observe`` on a handle, each split by the kind of the turn (normal, Outpost, possessed) read from
the true state. The counts are what the test was shown, an upper bound on what it checks: a test
that looks at every fourth call is shown four times what it checks. A zero is exact. Batches of
more than ``MAX_ROWS`` rows (the timing tests) are not counted. Slow: it reads the true state of
every turn of every row. With ``REACH_OUT=<file>`` it also writes the counts as JSON.
"""

import json
import os
import re
from collections import Counter, defaultdict

import dominion as dm
import dominion.batch as dbatch
import pytest
from dominion import layout

MAX_ROWS = 512
KIND = re.compile(r"turn: Turn \{.*?kind: (\w+)", re.DOTALL)

current: list[str | None] = [None]
counts: dict[str, Counter] = defaultdict(Counter)
known: dict[tuple, str] = {}

real_game = dm.Game
real_reset, real_step = dbatch.VecEnv.reset, dbatch.VecEnv.step
real_sample, real_true = dbatch.VecEnv.sample_game, dbatch.VecEnv.debug_true_game


def count_rows(env, batch) -> None:
    if current[0] is None:
        return
    here = counts[current[0]]
    if env.n > MAX_ROWS:
        here["batches_not_counted"] += 1
        return
    tp, subject = layout.get(batch.obs, "turn_player"), layout.get(batch.obs, "subject")
    actor, number = layout.get(batch.obs, "actor"), layout.get(batch.obs, "turn_number")
    for i in range(env.n):
        key = (id(env), int(batch.game[i]), int(number[i]))
        if key not in known:
            known[key] = KIND.search(env.debug_true_state(i)).group(1)
        here["rows"] += 1
        here["rows_" + known[key]] += 1
        if known[key] == "Possessed":
            here["possessed_for_the_possessed_player" if subject[i] == tp[i] else "possessed_for_the_possessor"] += 1
        assert known[key] == "Possessed" or not (actor[i] != tp[i] and subject[i] == tp[i])


def reset(self, out=None):
    out = real_reset(self, out)
    count_rows(self, out)
    return out


def step(self, actions, out=None):
    out = real_step(self, actions, out)
    count_rows(self, out)
    return out


class Handle:
    """A game handle whose ``observe`` counts the kind of the turn it observes."""

    def __init__(self, game):
        self._game = game

    def observe(self, viewer):
        if current[0] is not None and not self._game.over:
            kind = KIND.search(self._game.debug_true_state()).group(1)
            counts[current[0]]["observes"] += 1
            counts[current[0]]["observes_" + kind] += 1
        return self._game.observe(viewer)

    def clone(self, seed):
        return Handle(self._game.clone(seed))

    def determinize(self, viewer, seed):
        return Handle(self._game.determinize(viewer, seed))

    def __getattr__(self, name):
        return getattr(self._game, name)


class HandleType(type):
    def __instancecheck__(cls, value):
        return isinstance(value, (real_game, Handle))


class Game(metaclass=HandleType):
    def __new__(cls, *args, **kwargs):
        return Handle(real_game(*args, **kwargs))


dbatch.VecEnv.reset, dbatch.VecEnv.step = reset, step
dbatch.VecEnv.sample_game = lambda self, i, seed: Handle(real_sample(self, i, seed))
dbatch.VecEnv.debug_true_game = lambda self, i, seed: Handle(real_true(self, i, seed))
dm.Game = Game


@pytest.hookimpl(hookwrapper=True)
def pytest_runtest_call(item):
    current[0] = item.nodeid.split("::", 1)[1]
    known.clear()
    yield
    current[0] = None


def pytest_terminal_summary(terminalreporter):
    terminalreporter.section("reach: rows and observations by the kind of turn")
    for name, c in sorted(counts.items()):
        if c["rows"] or c["observes"]:
            shown = " ".join(f"{k}={v}" for k, v in sorted(c.items()))
            terminalreporter.write_line(f"{name}: {shown}")
    if "REACH_OUT" in os.environ:
        with open(os.environ["REACH_OUT"], "w") as f:
            json.dump({k: dict(v) for k, v in counts.items()}, f, indent=1, sort_keys=True)
