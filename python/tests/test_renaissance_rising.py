"""The Renaissance and Rising Sun cards and Events through ``Game``: a policy buys and plays them
and reaches each card's and Event's decisions."""

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOMS = [
    (
        ["Hideout", "Scholar", "Seer", "Old Witch", "Aristocrat", "Artist", "Rice", "Village", "Throne Room", "Moat"],
        ["Amass", "Gather", "Sea Trade"],
    ),
    (
        ["Rice Broker", "Hideout", "Old Witch", "Village", "Market", "Smithy", "Workshop", "Militia", "Harem", "Moat"],
        ["Sea Trade"],
    ),
]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")
ASKS = ["Hideout", "Scholar", "Seer", "Old Witch", "Rice Broker", "Amass", "Gather", "Sea Trade"]


def test_the_renaissance_and_rising_sun_cards_from_python():
    asked = {dm.card_number(c): 0 for c in ASKS}
    for kingdom, events in KINGDOMS:
        wanted = [choice_of(c) for c in events + kingdom]
        for seed in range(80):
            g = dm.Game(kingdom, seed, landscapes=events, auto_single=False)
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
            g.observe(0)
    print(f"asked={asked}")
    assert all(asked.values())
