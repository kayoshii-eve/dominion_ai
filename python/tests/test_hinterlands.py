"""The Hinterlands cards through ``Game``: a policy buys them, plays what it holds and reaches a
decision of each that asks one. Highway is refused: no field of a row holds its cost reduction."""

import pytest

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = [
    "Crossroads",
    "Margrave",
    "Oasis",
    "Stables",
    "Spice Merchant",
    "Wheelwright",
    "Witch's Hut",
    "Jack of All Trades",
    "Develop",
    "Cartographer",
]
ASKING = [c for c in KINGDOM if c != "Crossroads"]
PLAYS = [choice_of(c) for c in KINGDOM]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_hinterlands_cards_from_python():
    asked = {dm.card_number(c): 0 for c in ASKING}
    played = {c: 0 for c in PLAYS}
    for seed in range(60):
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
                prefer = PLAYS if asker == BUY else PLAYS + [PLAY_ALL]
                action = next((c for c in prefer if mask[c]), action) if seed % 2 else action
            if kind == TURN and action in played and asker != BUY:
                played[action] += 1
            g.step(action)
        if all(asked.values()) and all(played.values()):
            break
    print(f"asked={asked} played={played}")
    assert all(asked.values()) and all(played.values())


def test_a_game_with_highway_is_refused():
    with pytest.raises(dm.SetupError, match="Highway"):
        dm.Game(["Highway"] + KINGDOM[1:], 1)
