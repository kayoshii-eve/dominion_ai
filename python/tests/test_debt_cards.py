"""The six cards around Debt through ``Game``: a policy buys and plays them, reaches the decision of
each that asks one, and holds Debt."""

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

CARDS = ["Root Cellar", "Imperial Envoy", "Forum", "Craftsman", "Gold Mine", "Engineer"]
KINGDOM = CARDS + ["Village", "Throne Room", "Smithy", "Moat"]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")
ASKS = ["Forum", "Craftsman", "Gold Mine", "Engineer"]


def test_the_cards_around_debt_from_python():
    asked = {dm.card_number(c): 0 for c in ASKS}
    wanted = [choice_of(c) for c in KINGDOM[:-2]]
    owed = 0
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
                # One of the wanted cards on offer, a different one from game to game.
                order = wanted[seed % len(wanted) :] + wanted[: seed % len(wanted)]
                prefer = order if asker == BUY else order + [PLAY_ALL]
                action = next((c for c in prefer if mask[c]), action)
            g.step(action)
            owed += int(layout.get(g.observe(0)[0], "debt").any())
    print(f"asked={asked} owed={owed}")
    assert all(asked.values())
    assert owed
