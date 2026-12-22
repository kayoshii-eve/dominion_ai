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


def test_the_readme_has_its_four_examples():
    assert len(examples()) == 4


def test_the_landscape_example_runs():
    space = run('traits={"Cheap": "Village"')
    assert space["game"].decision is not None


def test_the_two_agent_example_runs():
    """Random kingdoms: runs the example as written, which reaches no possessed turn; its routing
    in possessed and Outpost turns is test_possession.py::test_act_split_and_join_...."""
    space = run("dm.act(batch, a, b)")
    assert space["batch"].obs.shape == (64, dm.OBS_LEN)
    assert dm.layout is layout and dm.policies.BigMoney is not None


def test_the_transition_example_links_each_player_to_its_own_next_row():
    """Random kingdoms played uniformly: no possessed turn and almost no Outpost turn. The same
    claims in a Possession kingdom are the two tests below that run it there."""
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


def test_the_transition_example_makes_no_final_transition_for_a_game_cut_off_by_the_turn_limit():
    """With a limit of 15 turns no game of random play ends by its rules, so no game has a
    result: the example must not turn the cut-off games into transitions that end with reward 0
    and no next observation, which reads as a tie.
    With 15 turns of uniform play in random kingdoms, no possessed turn is reached, and no Outpost
    turn but by chance: a game cut off inside a possessed turn is not covered by this test.
    """
    (code,) = [c for c in examples() if "transitions = []" in c]
    assert "dm.VecEnv(n=8, seed=4)" in code
    limited = code.replace("dm.VecEnv(n=8, seed=4)", "dm.VecEnv(n=8, seed=4, turn_limit=15)")
    space: dict = {}
    exec(compile(limited, str(README), "exec"), space)
    transitions = space["transitions"]
    assert space["env"].turn_limit == 15 and len(transitions) > 50, "the example still makes transitions"
    assert [t for t in transitions if t[3] is None] == [], "no transition of a cut-off game ends the game"
    assert all(t[2] == 0 for t in transitions)
    assert not space["pending"] or len(space["pending"]) <= 2 * 8, "no entry is kept for a game that ended"


def test_the_memory_example_keys_by_game_number():
    """Random kingdoms: the game numbers a policy keys its memory by do not depend on the kind of
    a turn; no possessed turn is reached."""
    space = run("class Remembers")
    a, b, batch = space["a"], space["b"], space["batch"]
    assert set(a.seen) | set(b.seen) <= set(range(int(batch.game.max()) + 1))
    assert sum(a.seen.values()) + sum(b.seen.values()) == 16 * 100
    assert np.all(batch.game >= 0)


def test_the_transition_example_gives_a_possessed_turn_s_decisions_to_the_possessor():
    """In a possessed turn the possessor decides: the row is the possessor's, and the example
    keys it by ``seat``, the deciding player, so the transition is the possessor's own, from its
    last row before to its next row after. The possessed player decides nothing in that turn, so
    one of its transitions spans it. A key by the turn's player would pair a possessor's row with
    the possessed player's next row. The game number of each transition is recorded beside it,
    without changing what the example appends."""
    from possession import KINGDOM, Possessor, possessed

    (code,) = [c for c in examples() if "transitions = []" in c]
    code = code.replace("dm.VecEnv(n=8, seed=4)", f"dm.VecEnv(n=8, seed=4, kingdom={KINGDOM!r})")
    code = code.replace("dm.policies.Uniform(seed=5)", "Possessor(5)")
    code = code.replace("transitions = []", "transitions = []\ngames = []")
    final = "transitions.append((obs, action, int(batch.outcome[i, seat]), None))"
    step = "transitions.append((obs, action, 0, batch.obs[i].copy()))"
    assert code.count(final) == code.count(step) == 1
    code = code.replace(final, final + "; games.append(int(batch.ended_game[i]))")
    code = code.replace(step, step + "; games.append(int(batch.game[i]))")
    space: dict = {"Possessor": Possessor}
    exec(compile(code, str(README), "exec"), space)
    transitions, games = space["transitions"], space["games"]
    assert len(transitions) == len(games)
    possessed_turns = set()
    for (obs, _, _, after), g in zip(transitions, games):
        for row in (obs,) if after is None else (obs, after):
            if possessed(row):
                possessed_turns.add((g, int(layout.get(row, "turn_player")), int(layout.get(row, "turn_number"))))
    into, out_of, inside, spanning = 0, 0, 0, 0
    for (obs, _, reward, after), g in zip(transitions, games):
        assert layout.get(obs, "actor") == layout.get(obs, "viewer"), "a row is its decider's"
        if after is None:
            continue
        viewer = int(layout.get(obs, "viewer"))
        assert layout.get(after, "viewer") == viewer, "the same player's next row"
        before_possessed, after_possessed = bool(possessed(obs)), bool(possessed(after))
        inside += before_possessed and after_possessed
        into += not before_possessed and after_possessed
        out_of += before_possessed and not after_possessed
        t0, t1 = int(layout.get(obs, "turn_number")), int(layout.get(after, "turn_number"))
        spanning += any((g, viewer, t) in possessed_turns for t in range(t0 + 1, t1))
    print(f"transitions={len(transitions)} possessor: into={into} inside={inside} out of={out_of}; possessed: spanning={spanning}")
    assert into > 0 and inside > 0 and out_of > 0 and spanning > 0


def test_the_transition_example_continues_a_player_s_rows_after_an_outpost_turn():
    """After an Outpost turn the same player's rows simply continue: the example, run in the fixed
    kingdom of Possession and Outpost with a policy that plays them, links a row to the same
    player's next row, with reward 0, also where that row is in the player's own next turn. Such
    a pair of rows (the same turn player, turn numbers one apart, neither row in a possessed turn)
    can only come from an Outpost turn, since turns otherwise alternate: this is inferred from the
    turn numbers, not read from the state, and the test needs many of them."""
    from possession import KINGDOM, Possessor, possessed

    (code,) = [c for c in examples() if "transitions = []" in c]
    code = code.replace("dm.VecEnv(n=8, seed=4)", f"dm.VecEnv(n=8, seed=4, kingdom={KINGDOM!r})")
    code = code.replace("dm.policies.Uniform(seed=5)", "Possessor(5)")
    space: dict = {"Possessor": Possessor}
    exec(compile(code, str(README), "exec"), space)
    own_next_turn = 0
    for obs, _, reward, after in space["transitions"]:
        if after is None:
            continue
        assert reward == 0 and layout.get(after, "viewer") == layout.get(obs, "viewer")
        viewer, t0, t1 = int(layout.get(obs, "viewer")), int(layout.get(obs, "turn_number")), int(layout.get(after, "turn_number"))
        own = layout.get(obs, "turn_player") == viewer and layout.get(after, "turn_player") == viewer
        own_next_turn += bool(own and t1 == t0 + 1 and not possessed(obs) and not possessed(after))
    print(f"transitions={len(space['transitions'])} into the player's own next turn={own_next_turn}")
    assert own_next_turn > 30, own_next_turn
