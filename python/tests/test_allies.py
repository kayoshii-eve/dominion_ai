"""The Allies cards through ``Game``: a policy buys them, plays what it holds and reaches a
decision of each that asks one. Marquis asks only for a hand over ten, which these games rarely
reach."""

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = [
    "Town",
    "Innkeeper",
    "Marquis",
    "Hunter",
    "Sentinel",
    "Modify",
    "Carpenter",
    "Courier",
    "Barbarian",
    "Village",
]
ASKING = [c for c in KINGDOM if c not in ("Marquis", "Village")]
PLAYS = [choice_of(c) for c in KINGDOM]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_allies_cards_from_python():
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
