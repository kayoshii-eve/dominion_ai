"""The cards that trash, or gain from the trash, through ``Game``: a policy buys, plays and buys the
Events until each is reached. Investment gives victory tokens, which a row cannot say."""

import pytest

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = [
    "Feodum",
    "Graverobber",
    "Rogue",
    "Lurker",
    "Mint",
    "Market Square",
    "Squire",
    "Rats",
    "Chapel",
    "Village",
]
EVENTS = ["Raid", "Maelstrom"]
PLAYS = [choice_of(c) for c in ("Village", "Graverobber", "Rogue", "Lurker", "Mint", "Chapel")]
BUYS = [
    choice_of(c)
    for c in ("Raid", "Maelstrom", "Mint", "Graverobber", "Rogue", "Feodum", "Lurker", "Chapel", "Silver")
]
TURN = 0
BUY = layout.PHASES.index("buy")


def test_the_trash_cards_from_python():
    reached = {c: 0 for c in PLAYS[1:5] + [choice_of(e) for e in EVENTS]}
    for seed in range(60):
        g = dm.Game(KINGDOM, seed, landscapes=EVENTS, auto_single=False)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            _, _, kind, asker, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == TURN and step == 0:
                wanted = BUYS if asker == BUY else PLAYS + [PLAY_ALL]
                ranked = wanted[seed % len(wanted) :] + wanted[: seed % len(wanted)]
                action = next((c for c in ranked if mask[c]), action)
            if kind == TURN and action in reached:
                reached[action] += 1
            g.step(action)
        g.observe(0)
        if all(reached.values()):
            break
    assert all(reached.values()), reached


def test_investment_is_refused_for_its_tokens():
    with pytest.raises(ValueError, match="victory tokens"):
        dm.Game(["Investment"] + KINGDOM[1:], 0)
