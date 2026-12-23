"""The bots a net is measured against (dominion.selfplay.opponents): each uses its cards where the
kingdom holds them, is BigMoneyGreening where it does not, and answers every decision legally."""

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.bots import BigMoneyGreening
from dominion.policies import Uniform, choice_of
from dominion.selfplay import opponents
from dominion.selfplay.kingdoms import BASE
from dominion.selfplay.opponents import ChapelMoney, DoubleWitch, VillageSmithy
from test_bots import PILES, Agree, Checked, scripted

WITH_ALL = ["Chapel", "Smithy", "Village", "Witch", "Cellar", "Moat", "Militia", "Library", "Bandit", "Bureaucrat"]
WITHOUT = ["Smithy", "Cellar", "Moat", "Militia", "Library", "Bandit", "Bureaucrat", "Market", "Mine", "Remodel"]
"""No Chapel, no Witch, and Smithy without Village."""


class Used:
    """Records which cards a policy bought, played as an Action and picked inside Chapel."""

    def __init__(self, policy):
        self.policy, self.seen = policy, set()

    def __call__(self, obs, mask):
        actions = self.policy(obs, mask)
        for row, action in zip(obs, actions):
            if layout.get(row, "asker_kind") == 0:
                self.seen.add((layout.PHASES[layout.get(row, "asker")], int(action)))
            elif layout.get(row, "asker") == dm.card_number("Chapel"):
                self.seen.add(("chapel", int(action)))
        return actions


@pytest.mark.parametrize("bot", opponents.OPPONENTS)
def test_a_bot_buys_and_plays_its_cards_and_no_other_kingdom_card(bot):
    mine = Used(bot(3))
    dm.play(dm.VecEnv(32, 11, kingdom=WITH_ALL), mine, Uniform(4), 64)
    for card in WITH_ALL:
        named = card in bot.CARDS
        assert (("buy", choice_of(card)) in mine.seen) == named, card
        assert (("action", choice_of(card)) in mine.seen) == named, card
    if bot is ChapelMoney:
        trashed = {a for phase, a in mine.seen if phase == "chapel"}
        assert trashed == {dm.STOP, *(choice_of(c) for c in ("Curse", "Estate", "Copper"))}


@pytest.mark.parametrize("bot", opponents.OPPONENTS)
def test_without_its_cards_a_bot_answers_as_big_money_greening_on_every_row(bot):
    agree = Agree(bot(7), BigMoneyGreening(7))
    dm.play(dm.VecEnv(32, 3, kingdom=WITHOUT), agree, Uniform(2), 64)
    assert agree.rows > 1000


@pytest.mark.parametrize("bot", opponents.OPPONENTS)
def test_every_answer_is_legal_in_random_base_kingdoms(bot):
    """The other side draws uniformly, so it buys every card and asks the bot every decision an
    Attack of the base set asks."""
    rng = np.random.default_rng(5)
    for seed in range(12):
        others = [c for c in BASE if c not in bot.CARDS]
        kingdom = [*bot.CARDS, *rng.choice(others, 10 - len(bot.CARDS), replace=False).tolist()]
        for names in (kingdom, rng.choice(BASE, 10, replace=False).tolist()):
            tally = dm.play(dm.VecEnv(8, seed, kingdom=names), Checked(bot(seed)), Uniform(seed + 1), 8)
            assert tally.games == 8 and tally.limited == 0


def chapel_picks(own, provinces, offered):
    obs, mask = scripted(own={"Chapel": 1, **own}, piles={**PILES, "Province": provinces}, offered=offered)
    layout.get(obs, "asker_kind")[...] = 1
    layout.get(obs, "asker")[...] = dm.card_number("Chapel")
    return int(ChapelMoney(0)(obs, mask)[0])


def test_chapel_trashes_curses_early_estates_and_copper_once_it_has_a_silver():
    all_four = ("Curse", "Estate", "Copper", "Province")
    assert chapel_picks({"Copper": 7}, 8, all_four) == choice_of("Curse")
    assert chapel_picks({"Copper": 7}, 5, all_four[1:]) == choice_of("Estate")
    assert chapel_picks({"Copper": 7}, 4, all_four[1:]) == dm.STOP
    assert chapel_picks({"Copper": 7, "Silver": 1}, 4, all_four[1:]) == choice_of("Copper")
    assert chapel_picks({"Copper": 7, "Silver": 1}, 8, ("Province", "Duchy")) == dm.STOP


def test_village_is_played_before_smithy():
    held = dict(own={"Village": 1, "Smithy": 1}, piles={**PILES, "Village": 10}, phase="action")
    obs, mask = scripted(**held, offered=("Smithy", "Village"))
    assert VillageSmithy(0)(obs, mask)[0] == choice_of("Village")


def test_the_table_measures_each_bot_against_big_money_greening():
    """A short run of the module's command. Double Witch is far ahead at any seed."""
    result = opponents.against_greening(DoubleWitch(1), tuple(WITH_ALL), games=100, seed=1, rows=32)
    assert result.games == 100 and result.limited == 0
    assert 0.8 < result.low <= result.share <= result.high
    assert 20 < result.turns < 80
