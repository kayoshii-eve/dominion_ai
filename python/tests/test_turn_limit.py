"""Every game ends: a game whose turn number passes the turn limit ends there, marked."""

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.policies import BigMoney, Uniform
from possession import KINGDOM as POSSESSION_KINGDOM
from possession import NeverEnds, Reach

KINGDOM = ["Village", "Smithy", "Militia", "Moat", "Market", "Cellar", "Chapel", "Library", "Witch", "Mine"]


def never_buy(obs, mask):
    return np.where(mask[:, dm.STOP], dm.STOP, mask.argmax(axis=1))


def points_out(batch, i):
    """The points of both players together in the game that ended in row ``i``, counted from what is
    public: the cards of the base game with points that are in neither the Supply nor the trash. The
    three starting Estates of each player are not from the pile of eight."""
    slots = batch.ended_card[i].tolist()
    total = 0
    for name, worth, cards in (("Estate", 1, 14), ("Duchy", 3, 8), ("Province", 6, 8), ("Curse", -1, 10)):
        k = slots.index(dm.card_number(name))
        total += worth * (cards - int(batch.ended_supply[i, k]) - int(batch.ended_trash[i, k]))
    return total


def test_games_that_never_end_by_the_rules_end_at_the_limit_and_are_counted():
    """Games in which nobody buys, so no Outpost or Possession is ever in a deck: no extra turn is
    reached; the limit with extra turns is test_games_with_possessed_and_outpost_turns_end_at_the_limit_and_are_counted."""
    limit, n = 20, 4
    env = dm.VecEnv(n, 1, turn_limit=limit)
    batch = env.reset()
    highest = np.zeros(n, np.int64)
    limited = 0
    while limited < 12:
        shown = layout.get(batch.obs, "turn_number").astype(np.int64)
        playing = batch.game.copy()
        batch = env.step(never_buy(batch.obs, batch.mask), out=batch)
        highest = np.maximum(highest, shown)
        assert (layout.get(batch.obs, "turn_number") <= limit).all()
        assert not batch.ended_limit[~batch.done].any()
        for i in np.flatnonzero(batch.done):
            limited += 1
            assert batch.ended_limit[i] and batch.ended_game[i] == playing[i]
            assert highest[i] == limit, "the game was shown at the limit's turn, never after"
            pasture = dm.card_number("Pasture") in batch.ended_card[i]
            each = 6 if pasture else 3
            assert batch.score[i].tolist() == [each, each], "three Estates each, and Shepherd's Pasture counts them again"
            assert (batch.outcome[i] == 0).all() and (batch.agent_outcome[i] == 0).all()
            highest[i] = 0
    print(f"limit={limit} games ended at the limit={limited}")


def test_games_with_possessed_and_outpost_turns_end_at_the_limit_and_are_counted():
    """A possessed turn and an Outpost turn take a turn number like any other, so a game that buys
    them and no Province ends at the limit as the others do: its rows show a number at most the
    limit, it ends marked, and the last turn shown is the limit's. The test needs
    rows of possessed and Outpost turns on the way."""
    limit, n = 60, 8
    env = dm.VecEnv(n, 3, kingdom=POSSESSION_KINGDOM, turn_limit=limit)
    policy, reach, batch = NeverEnds(1), Reach(env), env.reset()
    highest, limited, calls = np.zeros(n, np.int64), 0, 0
    while limited < 16 and calls < 20_000:
        reach.see(batch)
        shown = layout.get(batch.obs, "turn_number").astype(np.int64)
        playing = batch.game.copy()
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
        calls += 1
        highest = np.maximum(highest, shown)
        assert (layout.get(batch.obs, "turn_number") <= limit).all()
        for i in np.flatnonzero(batch.done):
            limited += 1
            assert batch.ended_limit[i] and batch.ended_game[i] == playing[i]
            assert highest[i] == limit, "the game was shown at the limit's turn, never after"
            assert batch.score[i].sum() == points_out(batch, i)
            highest[i] = 0
    assert limited == 16, f"{limited} games ended in {calls} calls"
    reach.need("limit", 50, 250)


def test_play_ends_games_that_nobody_buys_in_and_counts_them():
    """Games in which nobody buys: no extra turn is reached (the tally of games with extra turns is in
    test_possession.py)."""
    tally = dm.play(dm.VecEnv(2, 1, turn_limit=30), never_buy, never_buy, 5)
    assert (tally.games, tally.limited, tally.ties, tally.wins) == (5, 5, 0, [0, 0])
    assert "ended at the turn limit" in tally.table()
    tally = dm.play(dm.VecEnv(2, 1), never_buy, never_buy, 1)
    assert (tally.games, tally.limited) == (1, 1), "the default limit ends the game before any overflow"


def test_no_game_of_big_money_against_uniform_reaches_the_default_limit():
    """Random kingdoms, Big Money against Uniform: no possessed turn and Outpost turns only by chance."""
    tally = dm.play(dm.VecEnv(64, 1), BigMoney(1), Uniform(2), 300)
    assert tally.limited == 0, tally.table()


def test_a_handle_past_its_limit_is_over_and_says_why():
    g = dm.Game(KINGDOM, 3, turn_limit=12)
    assert g.turn_limit == 12 and g.result is None
    steps = 0
    while not g.over:
        g.step(int(never_buy(None, g.legal_mask()[None])[0]))
        steps += 1
    (score, outcome, turns, limited) = g.result
    assert limited and score == (3, 3) and outcome == (0, 0) and 12 < turns <= 14
    assert g.decision is None
    for call in (lambda: g.step(dm.STOP), g.legal_mask, lambda: g.observe(0)):
        with pytest.raises(dm.GameOverError, match="turn limit 12"):
            call()
    assert g.clone(1).over and g.determinize(0, 1).result == g.result
    print(f"steps to the limit of 12 turns: {steps}")


def test_a_batch_scores_a_game_cut_at_the_limit_as_a_handle_that_played_it_does():
    """Big Money against Uniform, cut at 30 turns: the row of each cut game carries the points and the
    outcome of a handle given the same answers from the same seeds, the leader on points wins, and
    ``Tally`` leaves every one of these games out of its wins."""
    n, limit = 16, 30
    env = dm.VecEnv(n, 1, kingdom=KINGDOM, turn_limit=limit)
    a, b = BigMoney(1), Uniform(2)
    batch = env.reset()
    alone = {g: dm.Game(KINGDOM, dm.game_seeds(1, g)[1], turn_limit=limit) for g in range(n)}
    cut = 0
    while cut < 40:
        answers = dm.act(batch, a, b)
        for g, x in zip(batch.game.tolist(), answers.tolist()):
            alone.setdefault(g, dm.Game(KINGDOM, dm.game_seeds(1, g)[1], turn_limit=limit)).step(x)
        batch = env.step(answers, out=batch)
        for i in np.flatnonzero(batch.done):
            score, outcome, _, limited = alone.pop(int(batch.ended_game[i])).result
            assert limited == batch.ended_limit[i]
            assert (tuple(batch.score[i]), tuple(batch.outcome[i])) == (score, outcome)
            assert sum(score) == points_out(batch, i)
            assert np.sign(score[0] - score[1]) == outcome[0] == -outcome[1], "the points decide"
            cut += limited
    tally = dm.play(dm.VecEnv(n, 1, kingdom=KINGDOM, turn_limit=limit), a, b, 40)
    assert tally.scored + tally.limited == 40 and sum(tally.wins) + tally.ties == tally.scored


def test_a_handle_at_the_largest_limit_ends_before_the_encoding_overflows():
    g = dm.Game(KINGDOM, 4, turn_limit=dm.MAX_TURN_LIMIT)
    while not g.over:
        mask = g.legal_mask()
        g.step(dm.STOP if mask[dm.STOP] else int(mask.argmax()))
    assert g.result[3] and dm.MAX_TURN_LIMIT < g.result[2] <= np.iinfo(np.int16).max


def test_the_limit_reaches_handles_taken_from_a_batch():
    env = dm.VecEnv(2, 5, turn_limit=7)
    env.reset()
    assert env.sample_game(0, 1).turn_limit == 7 and env.debug_true_game(1, 1).turn_limit == 7


def test_reset_into_out_clears_every_result_array_including_ended_limit():
    env = dm.VecEnv(4, 1, turn_limit=7)
    batch = env.reset()
    while not batch.ended_limit.any():
        batch = env.step(never_buy(batch.obs, batch.mask), out=batch)
    assert batch.done.any() and batch.ended_limit.any() and batch.ended_game.any()
    batch = env.reset(out=batch)
    assert not batch.done.any() and not batch.ended_limit.any()
    assert not batch.score.any() and not batch.outcome.any() and not batch.ended_game.any()
    assert not batch.ended_seat_a.any() and batch.game.tolist() == [0, 1, 2, 3]
    garbage = dm.Batch.empty(4)
    for a in garbage.arrays():
        a[...] = 1
    garbage = env.reset(out=garbage)
    assert not garbage.done.any() and not garbage.ended_limit.any(), "reset overwrites what was in out"


def test_the_turn_limit_and_the_row_count_are_read_from_the_native_environment():
    env = dm.VecEnv(3, 1, turn_limit=7)
    assert (env.turn_limit, env.n) == (7, 3) == (env._env.turn_limit, env._env.n)
    assert dm.VecEnv(2, 1).turn_limit == dm.DEFAULT_TURN_LIMIT
    assert dm.VecEnv(2, 1, turn_limit=dm.MAX_TURN_LIMIT).turn_limit == dm.MAX_TURN_LIMIT
    env.reset()
    assert env.sample_game(0, 1).turn_limit == 7
