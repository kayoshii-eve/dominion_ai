"""Matches between two players (dominion.selfplay.evaluation)."""

import numpy as np
import pytest

from dominion import ACTIONS, STOP, VecEnv, card_number, layout
from dominion.bots import GREENING, FixedBot, OwnAtMost, Rule, View, with_terminal
from dominion.policies import PLAY_ALL, choice_of
from dominion.selfplay import kingdoms
from dominion.selfplay.collect import TURN_CAP, Answer
from dominion.selfplay.evaluation import versus
from dominion.selfplay.tokens import NO_CARD, tokenize

SETS = kingdoms.split().new_sets
WITH_SMITHY = [k for k in SETS if "Smithy" in k][:8]
MONEY, SMITHY = FixedBot(GREENING, ()), FixedBot(with_terminal("Smithy"), ("Smithy",))


class Ranked:
    """Answers with the legal action it ranks highest; as a ``Policy`` here and as a ``Player`` below."""

    def __init__(self, *best: int):
        self.rank = np.arange(ACTIONS) / 1e6
        self.rank[list(best)] = np.arange(len(best), 0, -1)

    def __call__(self, obs, mask):
        return np.where(mask, self.rank, -1).argmax(1)


class RankedPlayer:
    def __init__(self, policy: Ranked):
        self.rank = policy.rank

    def answer(self, tokens, rows, roots):
        for j in (0, len(rows) - 1):
            game = roots.sample_game(int(rows[j]), 1)
            obs, mask = game.observe(game.decision[0])
            dealt = tokenize(obs[None], mask[None])
            np.testing.assert_array_equal(dealt.action[0], tokens.action[j][tokens.action[j] >= 0])
            np.testing.assert_array_equal(dealt.card_numbers[0], tokens.card_numbers[j][tokens.card[j] != NO_CARD])
        policy = np.where(tokens.action >= 0, self.rank[tokens.action], 0).astype(np.float32)
        return Answer(np.zeros(len(rows), np.int64), policy, np.zeros(len(rows), np.float32))


BUYER = Ranked(choice_of("Province"), choice_of("Gold"), choice_of("Silver"), PLAY_ALL, STOP)


def test_a_player_against_itself_is_even_on_every_kingdom():
    report = versus(SMITHY, SMITHY, WITH_SMITHY, 4, 1)
    assert report.rates == (0.5,) * len(WITH_SMITHY)
    assert report.low < report.rate == 0.5 < report.high


def test_swapping_the_players_mirrors_the_report():
    a, b = versus(SMITHY, MONEY, WITH_SMITHY, 8, 2), versus(MONEY, SMITHY, WITH_SMITHY, 8, 2)
    np.testing.assert_allclose(a.rates, 1 - np.array(b.rates))
    np.testing.assert_allclose((a.low, a.high), (1 - b.high, 1 - b.low))


def test_the_rates_are_those_of_the_games_played_one_kingdom_and_seating_at_a_time():
    names, pairs = WITH_SMITHY[:3], 6
    won = np.zeros((len(names), 2))
    for i, seed in enumerate(np.random.SeedSequence(3).generate_state(len(names), np.uint64)):
        for seat in (0, 1):
            env = VecEnv(pairs, int(seed), kingdom=names[i])
            batch, going = env.reset(), np.ones(pairs, bool)
            while going.any():
                smithy = batch.seat == seat
                batch = env.step(np.where(smithy, SMITHY(batch.obs, batch.mask), MONEY(batch.obs, batch.mask)))
                won[i, seat] += (batch.outcome[batch.done & going, seat] + 1).sum() / 2
                going &= ~batch.done
    report = versus(SMITHY, MONEY, names, pairs, 3)
    np.testing.assert_allclose(report.rates, won.sum(1) / (2 * pairs))
    assert report.rate > 0.5 and report.pairs == 18 and report.kingdoms == tuple(names)


def test_a_player_of_tokens_plays_as_the_same_player_of_rows():
    rows = versus(BUYER, MONEY, SETS[:6], 3, 4)
    tokens = versus(RankedPlayer(BUYER), MONEY, SETS[:6], 3, 4)
    assert (tokens.rates, tokens.low, tokens.high) == (rows.rates, rows.low, rows.high)
    assert tokens.habits.first_province == rows.habits.first_province


def test_how_many_games_run_at_once_does_not_change_the_result():
    few, many = (versus(SMITHY, MONEY, WITH_SMITHY, 2, 5, rows=r) for r in (1, 4096))
    assert few.rates == many.rates


def test_a_game_at_the_turn_cap_goes_to_the_player_ahead_on_points():
    nothing = Ranked(PLAY_ALL, STOP)
    one_estate = FixedBot((Rule("Estate", OwnAtMost("Estate", 3)),), ())
    level, ahead = versus(nothing, nothing, SETS[:2], 1, 6), versus(one_estate, nothing, SETS[:2], 1, 6)
    assert (level.rate, level.capped) == (0.5, 4)
    assert (ahead.rate, ahead.capped) == (1.0, 4)
    assert versus(nothing, one_estate, SETS[:2], 1, 6).rate == 0
    assert ahead.low < 1, "four wins do not say that it always wins"


def test_a_row_whose_game_is_over_is_not_read_again(monkeypatch):
    # A finished row plays on by the first legal action, which buys nothing, so its next game ends only
    # at the engine's limit of 1000 turns. With a Chapel the players here pass to a raised turn cap, one
    # Copper at a time: those rows are still open when the others reach that limit.
    monkeypatch.setattr("dominion.selfplay.evaluation.TURN_CAP", 900)

    def dawdles(bot):
        idle, slow = Ranked(choice_of("Copper"), PLAY_ALL, STOP), card_number("Chapel")
        return lambda obs, mask: np.where((layout.get(obs, "card") == slow).any(1), idle(obs, mask), bot(obs, mask))

    fast = [k for k in WITH_SMITHY if "Chapel" not in k][:2]
    slow = [k for k in SETS if "Chapel" in k][:1]
    one, other = dawdles(SMITHY), dawdles(MONEY)
    alone, together = versus(one, other, fast, 4, 9), versus(one, other, fast + slow, 4, 9)
    assert together.rates == (*alone.rates, 0.5) and together.capped == 8


class Noted:
    """Plays as ``bot`` and writes down the turns, the times it plays ``card`` and the turns of a first Province."""

    def __init__(self, bot, card):
        self.bot, self.card, self.turns, self.plays, self.firsts, self.provinces = bot, choice_of(card), 0, 0, [], 0

    def __call__(self, obs, mask):
        actions = self.bot(obs, mask)
        asker, turn = layout.get(obs, "asker"), layout.get(obs, "asker_kind") == 0
        self.plays += int((turn & (asker == layout.PHASES.index("action")) & (actions == self.card)).sum())
        self.turns += int((turn & (asker == layout.PHASES.index("buy")) & (layout.get(obs, "turn_bought") == 0)).sum())
        first = (actions == choice_of("Province")) & (View(obs).own_count("Province") == 0)
        self.provinces += int((turn & (asker == layout.PHASES.index("buy")) & (actions == choice_of("Province"))).sum())
        self.firsts += ((layout.get(obs, "turn_number")[first].astype(int) + 1) // 2).tolist()
        return actions


@pytest.mark.parametrize("card", ["Smithy", "Market"])  # Market gives buys: a turn has several Buy decisions
def test_habits_are_what_the_player_did(card):
    names = [k for k in SETS if card in k][:6]
    noted = Noted(FixedBot((Rule("Province"), Rule("Gold"), Rule(card), Rule("Silver")), (card,)), card)
    habits = versus(noted, MONEY, names, 3, 7).habits
    assert habits.actions_a_turn == pytest.approx(noted.plays / noted.turns) and noted.plays
    assert habits.first_province == pytest.approx(np.mean(noted.firsts))
    assert habits.provinces == pytest.approx(noted.provinces / 36) and noted.provinces > len(noted.firsts)


def test_habits_count_games_that_used_a_card_among_those_that_had_it():
    both = [k for k in SETS if {"Chapel", "Village"} <= set(k)][:3]
    user = FixedBot((Rule("Chapel", OwnAtMost("Chapel", 0)), Rule("Village", OwnAtMost("Village", 1)), *GREENING), ("Village", "Chapel"))
    habits = versus(user, MONEY, both, 4, 8).habits
    assert habits.chapel == habits.village == 1
    unused = versus(MONEY, user, both, 1, 8).habits
    assert unused.chapel == unused.village == unused.actions_a_turn == 0
    assert np.isnan(versus(user, MONEY, [k for k in SETS if "Chapel" not in k][:2], 1, 8).habits.chapel)


def test_a_match_too_small_for_an_interval_is_refused():
    for names, pairs in (((), 5), (SETS[:1], 1), (SETS[:3], 0)):
        with pytest.raises(ValueError):
            versus(MONEY, MONEY, names, pairs, 1)
