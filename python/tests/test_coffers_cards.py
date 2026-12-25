"""Nine cards around Coffers and Villagers through ``Game``: a policy buys them, plays what it holds
and reaches a decision of each that asks one. Priest is refused: no field of a row holds how often it
acts on a trash."""

import pytest

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

ACTIONS = ["Candlestick Maker", "Plaza", "Butcher", "Lackeys", "Silk Merchant", "Recruiter", "Sculptor", "Villain"]
KINGDOM = ACTIONS + ["Spices", "Village"]
ASKING = ["Plaza", "Butcher", "Recruiter", "Sculptor", "Villain"]
PLAYS = [choice_of(c) for c in ACTIONS]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_cards_from_python():
    asked = {dm.card_number(c): 0 for c in ASKING}
    buys = [choice_of(c) for c in KINGDOM[:-1]]
    played = {c: 0 for c in PLAYS}
    for seed in range(80):
        g = dm.Game(KINGDOM, seed, auto_single=False)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            _, _, kind, asker, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == CARD and asker in asked:
                asked[asker] += 1
            if kind == TURN and step == 0:
                prefer = buys if asker == BUY else PLAYS + [PLAY_ALL]
                action = next((c for c in prefer if mask[c]), action) if seed % 2 else action
            if kind == TURN and action in played and asker != BUY:
                played[action] += 1
            g.step(action)
        if all(asked.values()) and all(played.values()):
            break
    print(f"asked={asked} played={played}")
    assert all(asked.values()) and all(played.values())


def test_a_game_with_priest_is_refused():
    with pytest.raises(ValueError, match="Priest"):
        dm.Game(["Priest"] + KINGDOM[1:], 1)
