"""Possessed and Outpost turns through the per-agent bookkeeping: in a possessed turn the
possessor decides, so its rows, its answers and its transitions belong to the possessor."""

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from possession import KINGDOM, OUTPOST, POSSESSED, SCENARIOS, Possessor, Reach, TurnKinds, possessed

SIZES = {"possession": (16, 400), "attacks": (32, 300)}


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
    """Results and scores by agent in games that went through a possessed turn and an Outpost turn:
    each agent's column is that of its seat, whoever decided the game's last row."""
    env = dm.VecEnv(16, 13, kingdom=KINGDOM)
    a, b = Possessor(5), Possessor(6)
    reach, went_through = Reach(env), {}
    batch = env.reset()
    possessed_games, checked, with_both = set(), 0, 0
    for _ in range(1000):
        for game, kind in zip(batch.game.tolist(), reach.see(batch).tolist()):
            went_through.setdefault(game, set()).add(kind)
        for i in np.flatnonzero(possessed(batch.obs)):
            possessed_games.add(int(batch.game[i]))
        batch = env.step(dm.act(batch, a, b), out=batch)
        for i in np.flatnonzero(batch.done & ~batch.ended_limit):
            if int(batch.ended_game[i]) in possessed_games:
                seat_a = int(batch.ended_seat_a[i])
                assert (batch.agent_outcome[i] == batch.outcome[i, [seat_a, 1 - seat_a]]).all()
                assert (batch.agent_score[i] == batch.score[i, [seat_a, 1 - seat_a]]).all()
                assert batch.outcome[i].sum() == 0
                checked += 1
                with_both += {OUTPOST, POSSESSED} <= went_through[int(batch.ended_game[i])]
    assert checked > 10 and with_both > 10, (checked, with_both)
    reach.need("pays by seat", 780, 1850)


def rows_by_kind(kinds: np.ndarray, batch: dm.Batch) -> dict[str, np.ndarray]:
    """The rows of one batch by the turn they are in; a possessed turn's rows are split by who
    the decision is about: the possessed player (the possessor decides for it) or the possessor
    itself (it answers an attack on itself)."""
    tp, subject = layout.get(batch.obs, "turn_player"), layout.get(batch.obs, "subject")
    return {
        "outpost": np.flatnonzero(kinds == OUTPOST),
        "possessed, for the possessed player": np.flatnonzero((kinds == POSSESSED) & (subject == tp)),
        "possessed, for the possessor": np.flatnonzero((kinds == POSSESSED) & (subject != tp)),
    }


@pytest.mark.parametrize("scenario", SIZES)
def test_every_row_of_a_possessed_or_outpost_turn_is_what_its_decider_observes(scenario):
    """At every row written in a possessed or an Outpost turn, the row and its mask equal, byte
    for byte, what two other paths give the deciding player (and the other player's observation of that
    game lists no choice): a game dealt at random from what it
    knows (``sample_game``) and the true state (``debug_true_game``), each observed by the
    player the row is for. A leak of the possessed player's cards into the possessor's row, or
    the turn player's view in a row of its other turn, differs from both. A seed gives the same
    games on every run, so each floor is a share of the count this seed reaches (printed with
    ``-s``): in the possession scenario 800 of 1,297 Outpost rows and 250 of 417 rows for the
    possessed player (62 and 60 percent); in the attacks scenario 800 of 1,828 and 250 of 539 (44
    and 46 percent), and 30 of 49 rows where the possessor answers for itself (61 percent). The
    loop cannot stop reaching such rows unnoticed. The second scenario has the possessor buy and
    play attacks, so that it answers one for itself inside a possessed turn."""
    kingdom, policy = SCENARIOS[scenario]
    n, calls = SIZES[scenario]
    env = dm.VecEnv(n, 21, kingdom=kingdom)
    policy, kinds = policy(9), TurnKinds(env)
    batch = env.reset()
    checked = dict.fromkeys(rows_by_kind(np.zeros(n, np.int8), batch), 0)
    for call in range(calls):
        for kind, rows in rows_by_kind(kinds.of(batch), batch).items():
            for i in rows.tolist():
                seat = int(batch.seat[i])
                for g in (env.sample_game(i, 1000 * call + i), env.debug_true_game(i, 0)):
                    obs, mask = g.observe(seat)
                    assert obs.tobytes() == batch.obs[i].tobytes(), f"{kind}: call {call} row {i}"
                    assert mask.tobytes() == batch.mask[i].tobytes(), f"{kind}: call {call} row {i}"
                    assert g.decision[0] == seat
                    other_obs, other_mask = g.observe(1 - seat)
                    assert not other_mask.any() and layout.get(other_obs, "listed") == 0, f"{kind}: call {call} row {i}"
                checked[kind] += 1
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
    print(f"{scenario}: rows checked {checked}")
    floors = {"outpost": 800, "possessed, for the possessed player": 250}
    if scenario == "attacks":
        floors["possessed, for the possessor"] = 30
    for kind, floor in floors.items():
        assert checked[kind] > floor, (kind, checked)


@pytest.mark.parametrize("scenario", SIZES)
def test_act_split_and_join_give_every_row_to_the_agent_that_decides_it(scenario):
    """Each policy, called through ``act(..., with_ids=True)``, checks inside the call that it got
    exactly the rows its player decides (the row's ``actor`` is the seat of agent A for A and the
    other seat for B, whatever the turn is: a possessed turn's rows go to the possessor's agent,
    never the possessed player's), their game numbers and their arrays. Afterwards the actions
    ``act`` returned are each agent's answers in that agent's rows, and ``split`` and ``join``
    do the same by hand."""
    kingdom, policy = SCENARIOS[scenario]
    n, calls = SIZES[scenario]
    env = dm.VecEnv(n, 11, kingdom=kingdom)
    kinds, batch = TurnKinds(env), env.reset()
    holder: dict = {}
    answered: dict = {}

    def checking(name, inner):
        def answer(obs, mask, rows, games):
            decides_a = layout.get(holder["batch"].obs, "actor") == holder["batch"].seat_a
            want = np.flatnonzero(decides_a if name == "a" else ~decides_a)
            assert rows.tolist() == want.tolist(), f"agent {name} got the rows of the other agent"
            assert (layout.get(obs, "viewer") == (holder["batch"].seat_a[rows] if name == "a" else 1 - holder["batch"].seat_a[rows])).all()
            assert (games == holder["batch"].game[rows]).all()
            assert (obs == holder["batch"].obs[rows]).all() and (mask == holder["batch"].mask[rows]).all()
            for role, r in holder["roles"].items():
                counts[name, role] += int(np.isin(rows, r).sum())
            answered[name] = inner(obs, mask)
            return answered[name]

        return answer

    counts = {(who, role): 0 for who in "ab" for role in rows_by_kind(np.zeros(n, np.int8), batch)}
    a, b = checking("a", policy(1)), checking("b", policy(2))
    for _ in range(calls):
        holder["batch"], holder["roles"] = batch, rows_by_kind(kinds.of(batch), batch)
        assert (layout.get(batch.obs, "actor") == batch.seat).all()
        answered.clear()
        actions = dm.act(batch, a, b, with_ids=True)
        rows_a, rows_b = dm.split(batch)
        assert rows_a.tolist() == np.flatnonzero(layout.get(batch.obs, "actor") == batch.seat_a).tolist()
        assert sorted(rows_a.tolist() + rows_b.tolist()) == list(range(n))
        for name, rows in (("a", rows_a), ("b", rows_b)):
            if len(rows):
                assert (actions[rows] == answered[name]).all(), f"agent {name}'s answers are in the rows of its decisions"
        assert (dm.join(n, rows_a, answered.get("a", np.zeros(0, np.int64)), rows_b, answered.get("b", np.zeros(0, np.int64))) == actions).all()
        batch = env.step(actions, out=batch)
    print(f"{scenario}: rows answered {counts}")
    for who in "ab":
        assert counts[who, "outpost"] > 300 and counts[who, "possessed, for the possessed player"] > 100, counts
        if scenario == "attacks":
            assert counts[who, "possessed, for the possessor"] > 12, counts


def test_play_tallies_games_with_possessed_turns_as_an_independent_count_of_the_arrays():
    """``play``'s ``Tally`` equals a count made from the result arrays and the seed alone: the
    seat of agent A from ``game_seeds``, not from the batch, and the results by seat. It covers
    games whose last decision is made inside a possessed turn, where a player's result must go to
    the agent of its seat, not to the agent that decided last, and games with Outpost turns (found
    from the rows alone: a player's own turn right after its own turn, neither possessed). The
    floors are about half the counts this seed reaches (39, 272 and 299, printed with ``-s``)."""
    games, seed = 300, 12
    tally = dm.play(dm.VecEnv(32, seed, kingdom=KINGDOM), Possessor(3), Possessor(4), games)
    env, a, b = dm.VecEnv(32, seed, kingdom=KINGDOM), Possessor(3), Possessor(4)
    batch = env.reset()
    n, ending_on_possessed, with_possessed, with_outpost, seen, outposts = 0, 0, 0, 0, set(), set()
    last: dict[int, tuple[int, int, bool]] = {}
    want = dm.Tally()
    while n < games:
        was = possessed(batch.obs)
        seen.update(batch.game[was].tolist())
        for g, t, p, w in zip(
            batch.game.tolist(), layout.get(batch.obs, "turn_number").tolist(), layout.get(batch.obs, "turn_player").tolist(), was.tolist()
        ):
            if g in last and last[g][0] + 1 == t and last[g][1] == p and not last[g][2] and not w:
                outposts.add(g)
            if g not in last or last[g][0] != t:
                last[g] = (t, p, w)
        batch = env.step(dm.act(batch, a, b), out=batch)
        for i in np.flatnonzero(batch.done):
            if n == games:
                break
            n += 1
            ending_on_possessed += bool(was[i])
            with_possessed += int(batch.ended_game[i]) in seen
            with_outpost += int(batch.ended_game[i]) in outposts
            seat_a = dm.game_seeds(seed, int(batch.ended_game[i]))[2]
            assert seat_a == batch.ended_seat_a[i]
            if batch.ended_limit[i]:
                want.games, want.limited = want.games + 1, want.limited + 1
                want.first[0 if seat_a == 0 else 1] += 1
                continue
            outcome, score = batch.outcome[i], batch.score[i]
            want.games += 1
            for agent, mine in enumerate((seat_a, 1 - seat_a)):
                want.wins[agent] += int(outcome[mine] == 1)
                want.wins_first[agent] += int(outcome[mine] == 1 and mine == 0)
                want.points[agent] += int(score[mine])
                want.first[agent] += int(mine == 0)
                want.scored_first[agent] += int(mine == 0)
            want.ties += int(outcome[0] == 0)
    print(f"tally {tally}; games ending on a possessed row {ending_on_possessed}; with possessed rows {with_possessed}; with an Outpost turn {with_outpost}")
    assert tally == want
    assert ending_on_possessed > 20 and with_possessed > 150, (ending_on_possessed, with_possessed)
    assert tally.limited == 0 and tally.games == games
    assert with_outpost > 150, with_outpost
