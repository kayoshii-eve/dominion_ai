"""The first cards of Cornucopia and Guilds through ``Game``: a policy buys them, plays what it
holds, reaches each card's decision, and the player who is not deciding picks Advisor's discard."""

import dominion as dm
from dominion import layout
from dominion.policies import Uniform, choice_of

CARDS = [
    "Shop",
    "Menagerie",
    "Hamlet",
    "Hunting Party",
    "Horn of Plenty",
    "Carnival",
    "Remake",
    "Advisor",
    "Jester",
    "Soothsayer",
]
# Fairgrounds makes the eleventh pile, so each kingdom leaves one of the others out.
KINGDOMS = [CARDS[:9] + ["Fairgrounds"], CARDS[1:] + ["Fairgrounds"]]
ASKING = ["Shop", "Hamlet", "Horn of Plenty", "Remake", "Advisor", "Jester"]
PLAIN = ["Menagerie", "Hunting Party", "Carnival", "Soothsayer"]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_cornucopia_cards_from_python():
    asked = {dm.card_number(c): 0 for c in ASKING}
    played = {choice_of(c): 0 for c in PLAIN}
    buys = [choice_of(c) for c in ["Fairgrounds", *CARDS]]
    plays = [choice_of(c) for c in CARDS]
    for seed in range(60):
        g = dm.Game(KINGDOMS[seed % 2], seed, auto_single=False)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            actor, subject, kind, asker, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == CARD and asker in asked:
                asked[asker] += 1
                assert asker != dm.card_number("Advisor") or actor == subject
            if kind == TURN and step == 0:
                offered = [c for c in (buys if asker == BUY else plays) if mask[c]]
                if offered:
                    action = offered[int(policy.rng.integers(len(offered)))]
                if asker != BUY and action in played:
                    played[action] += 1
            g.step(action)
        if all(asked.values()) and all(played.values()):
            break
    print(f"asked={asked} played={played}")
    assert all(asked.values()) and all(played.values())
