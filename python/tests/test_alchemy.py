"""The Alchemy cards through ``Game``: a policy buys Potions and the cards they pay for, plays
what it holds, and reaches each card's decision and a Philosopher's Stone play."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = [
    "Familiar",
    "University",
    "Apprentice",
    "Transmute",
    "Philosopher's Stone",
    "Vineyard",
    "Village",
    "Market",
    "Smithy",
    "Throne Room",
]
STONE = choice_of("Philosopher's Stone")
BUYS = [
    choice_of(c)
    for c in ("Familiar", "Philosopher's Stone", "University", "Transmute", "Apprentice", "Potion", "Silver")
]
PLAYS = [choice_of(c) for c in ("Village", "Familiar", "University", "Apprentice", "Transmute")]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_alchemy_cards_from_python():
    asked = {dm.card_number(c): 0 for c in ("University", "Apprentice", "Transmute")}
    played = {c: 0 for c in PLAYS + [STONE]}
    for seed in range(40):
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
                prefer = BUYS if asker == BUY else PLAYS + [STONE, PLAY_ALL]
                action = next((c for c in prefer if mask[c]), action)
            if kind == TURN and action in played and asker != BUY:
                played[action] += 1
            g.step(action)
        assert int(np.asarray(layout.get(g.observe(0)[0], "turn_potions"))) >= 0
        if all(asked.values()) and all(played.values()):
            break
    print(f"asked={asked} played={played}")
    assert all(asked.values()) and all(played.values())
