"""The README's Python examples run as written and do what the README says."""

import re
from pathlib import Path

import numpy as np

import dominion as dm
from dominion import layout

README = Path(__file__).resolve().parents[2] / "README.md"


def examples() -> list[str]:
    return re.findall(r"^```python\n(.*?)^```", README.read_text(encoding="utf-8"), re.MULTILINE | re.DOTALL)


def run(fragment: str) -> dict:
    (code,) = [c for c in examples() if fragment in c]
    space: dict = {}
    exec(compile(code, str(README), "exec"), space)
    return space


def test_the_readme_has_its_three_examples():
    assert len(examples()) == 3


def test_the_two_agent_example_runs():
    space = run("dm.act(batch, a, b)")
    assert space["batch"].obs.shape == (64, dm.OBS_LEN)
    assert dm.layout is layout and dm.policies.BigMoney is not None


def test_the_transition_example_links_each_player_to_its_own_next_row():
    space = run("transitions = []")
    transitions = space["transitions"]
    final = [t for t in transitions if t[3] is None]
    assert len(final) > 10 and {t[2] for t in final} <= {-1, 0, 1}
    assert any(t[2] != 0 for t in final), "finished games pay their players"
    for obs, _, reward, after in transitions:
        if after is not None:
            assert reward == 0
            assert layout.get(after, "viewer") == layout.get(obs, "viewer"), "the same player's next row"
            assert layout.get(after, "turn_number") >= layout.get(obs, "turn_number")
    print(f"transitions={len(transitions)} final={len(final)}")


def test_the_memory_example_keys_by_game_number():
    space = run("class Remembers")
    a, b, batch = space["a"], space["b"], space["batch"]
    assert set(a.seen) | set(b.seen) <= set(range(int(batch.game.max()) + 1))
    assert sum(a.seen.values()) + sum(b.seen.values()) == 16 * 100
    assert np.all(batch.game >= 0)
