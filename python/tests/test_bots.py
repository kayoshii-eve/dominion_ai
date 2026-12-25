"""The fixed buy-rule bots (dominion.bots): legal, reproducible, the old Big Money as a rule, and
the rule's pick at scripted positions."""

import hashlib
import runpy
import sys
from pathlib import Path

import numpy as np
import pytest

import dominion as dm
from dominion import layout
from dominion.bots import (
    BigMilitia,
    BigMoneyGreening,
    BigMoneyRule,
    BigSmithy,
    OwnAtMost,
    Rule,
    View,
    pick,
)
from dominion.policies import BigMoney, Uniform, choice_of

BOTS = [BigMoneyRule, BigMoneyGreening, BigSmithy, BigMilitia]
KINGDOM = ["Smithy", "Militia", "Village", "Market", "Cellar", "Moat", "Chapel", "Witch", "Library", "Moneylender"]


class Checked:
    """Wraps a policy: asserts that every answer is legal and keeps a hash of all of them."""

    def __init__(self, policy):
        self.policy, self.digest, self.rows = policy, hashlib.sha256(), 0

    def __call__(self, obs, mask):
        actions = self.policy(obs, mask)
        assert mask[np.arange(len(mask)), actions].all(), "an illegal action"
        self.digest.update(np.asarray(actions, np.int64).tobytes())
        self.rows += len(actions)
        return actions


class Agree:
    """Answers with the first policy and asserts the second would answer the same on every row."""

    def __init__(self, first, second):
        self.first, self.second, self.rows = first, second, 0

    def __call__(self, obs, mask):
        a, b = self.first(obs, mask), self.second(obs, mask)
        assert (a == b).all(), np.flatnonzero(a != b)
        self.rows += len(a)
        return a


@pytest.mark.parametrize("bot", BOTS)
def test_every_answer_is_legal_over_200_games_in_random_kingdoms(bot):
    mine = Checked(bot(3))
    tally = dm.play(dm.VecEnv(64, 11), mine, Checked(Uniform(4)), 200)
    assert tally.games == 200 and mine.rows > 0
    assert tally.wins[0] > tally.wins[1], tally.table()


@pytest.mark.parametrize("bot", BOTS)
def test_a_bot_is_reproducible_from_its_seed(bot):
    def run(seed):
        mine = Checked(bot(seed))
        tally = dm.play(dm.VecEnv(32, 5, kingdom=KINGDOM), mine, Uniform(9), 60)
        return mine.digest.hexdigest(), tally.table()

    assert run(1) == run(1)
    assert run(1)[0] != run(2)[0], "the seed reaches the bot's uniform answers"


@pytest.mark.parametrize("kingdom", [None, KINGDOM])
def test_the_rule_form_of_big_money_answers_as_the_old_class_did_on_every_row(kingdom):
    agree = Agree(BigMoney(7), BigMoneyRule(7))
    tally = dm.play(dm.VecEnv(64, 3, kingdom=kingdom), agree, Uniform(2), 200)
    assert tally.games == 200 and agree.rows > 5000


def scripted(*, own, piles, offered, phase="buy", asker_kind=0):
    """One row at a decision of seat 0: own deck `own` (card -> count, in the hand zone), Supply
    piles `piles`, and the cards the mask offers (plus Stop)."""
    cards = sorted({dm.card_number(c) for c in (*own, *piles, *offered)})
    obs = np.zeros(dm.OBS_LEN, np.int16)
    layout.get(obs, "kinds")[...] = len(cards)
    layout.get(obs, "card")[...] = -1
    layout.get(obs, "card")[: len(cards)] = cards
    known = layout.get(obs, "known")
    for name, n in own.items():
        known[layout.ZONES.index("hand0"), cards.index(dm.card_number(name))] = n
    for name, n in piles.items():
        known[layout.ZONES.index("supply"), cards.index(dm.card_number(name))] = n
    layout.get(obs, "asker_kind")[...] = 0
    layout.get(obs, "step")[...] = 0
    layout.get(obs, "asker")[...] = layout.PHASES.index(phase)
    mask = np.zeros(dm.ACTIONS, np.bool_)
    mask[dm.STOP] = True
    for name in offered:
        mask[choice_of(name)] = True
    assert layout.get(obs, "known").any() and layout.get(obs, "viewer") == 0
    return obs[None], mask[None]


def answer(bot, **position):
    (action,) = bot(0)(*scripted(**position))
    return int(action)


PILES = {"Province": 8, "Duchy": 8, "Estate": 8, "Gold": 30, "Silver": 40, "Smithy": 10, "Militia": 10}
SIX = ("Gold", "Duchy", "Silver", "Estate", "Smithy", "Militia")
FOUR = ("Silver", "Estate", "Smithy", "Militia")


def test_scripted_position_one_a_deck_of_ten_with_six_coins_and_the_endgame_far_off():
    own = {"Copper": 7, "Estate": 3}
    for bot in BOTS[:2]:
        assert answer(bot, own=own, piles=PILES, offered=SIX) == choice_of("Gold")
    assert answer(BigSmithy, own=own, piles=PILES, offered=SIX) == choice_of("Gold")
    assert answer(BigSmithy, own=own, piles=PILES, offered=FOUR) == choice_of("Smithy")
    assert answer(BigMilitia, own=own, piles=PILES, offered=FOUR) == choice_of("Militia")
    assert answer(BigMoneyRule, own=own, piles=PILES, offered=FOUR) == choice_of("Silver")
    assert answer(BigMoneyRule, own=own, piles=PILES, offered=(*SIX, "Province")) == choice_of("Province")


def test_scripted_position_two_the_endgame_changes_what_greening_buys():
    own = {"Copper": 7, "Estate": 3}
    for left, six, two in ((4, "Duchy", "Silver"), (3, "Duchy", "Silver"), (2, "Duchy", "Estate")):
        piles = {**PILES, "Province": left}
        assert answer(BigMoneyGreening, own=own, piles=piles, offered=SIX) == choice_of(six)
        assert answer(BigMoneyGreening, own=own, piles=piles, offered=("Estate", "Copper")) == (
            choice_of("Estate") if left <= 2 else dm.STOP
        )
        assert answer(BigMoneyRule, own=own, piles=piles, offered=SIX) == choice_of("Gold")
        assert answer(BigMoneyRule, own=own, piles=piles, offered=("Estate", "Copper")) == dm.STOP
    assert answer(BigMoneyGreening, own=own, piles={**PILES, "Province": 5}, offered=SIX) == choice_of("Gold")


def test_scripted_position_three_a_second_terminal_waits_for_a_deck_of_sixteen():
    base = {"Copper": 7, "Estate": 3}
    for bot, card in ((BigSmithy, "Smithy"), (BigMilitia, "Militia")):
        c = choice_of(card)
        assert answer(bot, own={**base, card: 0}, piles=PILES, offered=FOUR) == c
        assert answer(bot, own={**base, card: 1, "Silver": 1}, piles=PILES, offered=FOUR) == choice_of("Silver")
        assert answer(bot, own={**base, card: 1, "Silver": 5}, piles=PILES, offered=FOUR) == c
        assert answer(bot, own={**base, card: 2, "Silver": 9}, piles=PILES, offered=FOUR) == choice_of("Silver")


def test_the_action_phase_plays_the_bots_terminal_and_nothing_else():
    own = {"Copper": 4, "Smithy": 1, "Militia": 1}
    held = dict(own=own, piles=PILES, offered=("Smithy", "Militia"), phase="action")
    assert answer(BigSmithy, **held) == choice_of("Smithy")
    assert answer(BigMilitia, **held) == choice_of("Militia")
    assert answer(BigMoneyRule, **held) == dm.STOP and answer(BigMoneyGreening, **held) == dm.STOP


def test_a_rule_needs_its_card_offered_and_every_condition():
    obs, mask = scripted(own={"Copper": 7}, piles=PILES, offered=("Gold", "Silver"))
    assert pick((Rule("Province"),), obs, mask)[0] == -1, "not offered"
    assert pick((Rule("Silver"), Rule("Gold")), obs, mask)[0] == choice_of("Silver"), "first rule that fires"
    assert pick((Rule("Gold", OwnAtMost("Copper", 6)), Rule("Silver")), obs, mask)[0] == choice_of("Silver"), "a condition fails"
    assert pick((Rule("Gold", OwnAtMost("Copper", 7)), Rule("Silver")), obs, mask)[0] == choice_of("Gold"), "it holds"


def test_the_baseline_script_prints_a_row_for_every_pair_on_both_kingdoms(monkeypatch, capsys):
    """A short run of examples/baseline.py (the table of the document is its 2,000-game run)."""
    script = Path(__file__).resolve().parents[1] / "examples" / "baseline.py"
    monkeypatch.setattr(sys, "argv", [str(script), "--games", "20", "--rows", "16"])
    runpy.run_path(str(script), run_name="__main__")
    lines = capsys.readouterr().out.splitlines()
    rows = [line for line in lines if line.startswith("| ") and not line.startswith(("| A ", "| ---"))]
    assert len(rows) == 20 and all(row.count("|") == 10 for row in rows), lines
    assert sum(line.startswith("Going first") for line in lines) == 2


def test_the_view_reads_the_own_deck_and_the_piles_of_real_rows():
    env = dm.VecEnv(32, 1)
    batch = env.reset()
    own_zones = [layout.ZONES.index(f"{z}0") for z in ("hand", "deck", "discard", "in_play", "tavern", "aside")]
    start = View(batch.obs)
    # Each Heirloom takes the place of one Copper of the seven (Dominion-Nocturne-Rules p.2). The drawn
    # kingdoms need not hold a card that brings one, so each is also read where it is named.
    heirlooms = 0
    for card, heirloom in (("Pooka", "Cursed Gold"), ("Pixie", "Goat"), ("Shepherd", "Pasture")):
        held = start.own_count(heirloom)
        assert (held == (start.pile(card) > 0)).all(), heirloom
        heirlooms = heirlooms + held
        named = View(dm.VecEnv(2, 1, kingdom=[card, *KINGDOM[1:]]).reset().obs)
        assert (named.pile(card) > 0).all() and (named.own_count(heirloom) == 1).all(), heirloom
        assert (named.own_count("Copper") == 6).all(), heirloom
    assert (start.own_count("Copper") == 7 - heirlooms).all() and (start.own_count("Estate") == 3).all()
    assert (start.pile("Province") == 8).all() and (start.pile("Curse") == 10).all()
    policy, rows = Uniform(1), np.arange(32)
    for _ in range(300):
        view, viewer, size = View(batch.obs), layout.get(batch.obs, "viewer"), layout.get(batch.obs, "size")
        assert (view.own_total() == sum(size[rows, z + viewer] for z in own_zones)).all()
        batch = env.step(policy(batch.obs, batch.mask), out=batch)
