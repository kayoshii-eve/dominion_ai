"""The Prosperity cards through ``Game``: a policy buys them, plays what it holds, and reaches
each card's decision. A row has no field for victory tokens, so the cards that give them are
refused."""

import pytest

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

CARDS = ["Worker's Village", "Bank", "Expand", "Rabble", "City", "Magnate", "Vault", "Anvil", "Forge", "King's Court"]
ASKERS = ["Expand", "Rabble", "Vault", "Anvil", "Forge", "King's Court"]
PLAYS = [
    choice_of(c)
    for c in ("King's Court", "Worker's Village", "City", "Vault", "Forge", "Expand", "Rabble", "Magnate", "Anvil")
]
MONEY = [choice_of("Gold"), choice_of("Silver")]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def test_the_prosperity_cards_from_python():
    asked = {dm.card_number(c): 0 for c in ASKERS}
    banked = 0
    for seed in range(200):
        # One card a game is bought first, then money: the cards costing seven are reached too.
        buys = [choice_of(CARDS[seed % len(CARDS)])] + MONEY
        g = dm.Game(CARDS, seed, auto_single=False)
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
                prefer = buys if asker == BUY else PLAYS + [PLAY_ALL, choice_of("Bank")]
                action = next((c for c in prefer if mask[c]), action)
                banked += asker != BUY and action == choice_of("Bank")
            g.step(action)
        g.observe(0)
        if all(asked.values()) and banked:
            break
    print(f"asked={asked} banked={banked}")
    assert all(asked.values()) and banked


@pytest.mark.parametrize("card", ["Monument", "Bishop"])
def test_a_game_with_a_victory_token_card_is_refused(card):
    with pytest.raises(ValueError, match="victory tokens"):
        dm.Game([card] + CARDS[:9], 1)
