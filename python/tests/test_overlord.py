"""Overlord and Debt through ``Game``: a policy buys Overlord (8 Debt, no coins), makes coins with
Festival, and plays Overlord. The mask of Overlord's choice is the rule written out, and paying off
Debt (``PAY_DEBT``) is offered at a card's decision too, uses a coin and no Buy, and asks the same
decision again (every decision is returned: ``auto_single`` is off)."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import PAY_DEBT, PLAY_ALL, Uniform, choice_of

KINGDOM = [
    "Overlord",
    "Festival",
    "Village",
    "Workshop",
    "Smithy",
    "Caravan",
    "Possession",
    "Throne Room",
    "Market",
    "Cellar",
]
OVERLORD = choice_of("Overlord")
ALLOWED = {choice_of(c) for c in ("Festival", "Village", "Workshop", "Smithy", "Throne Room", "Market", "Cellar")}
"""Actions costing at most 5 coins with no Potion and no Debt, neither Command nor Duration:
not Overlord (a Command costing Debt), Caravan (a Duration) or Possession (a Potion)."""
PLAYS = [choice_of(c) for c in ("Festival", "Market", "Overlord")]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")


def cards(mask: np.ndarray) -> set[int]:
    return {int(a) for a in np.flatnonzero(mask[dm.FIRST_CARD :]) + dm.FIRST_CARD}


def test_overlord_s_choice_and_paying_off_debt_from_python():
    choices, paid_at_card, paid_at_buy, offered = 0, 0, 0, set()
    for seed in range(40):
        g = dm.Game(KINGDOM, seed, auto_single=False)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            _, _, kind, asker, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == CARD and asker == dm.card_number("Overlord"):
                assert cards(mask) <= ALLOWED, sorted(dm.card_name(a - dm.FIRST_CARD) for a in cards(mask))
                offered |= cards(mask)
                assert not mask[dm.STOP]
                choices += 1
            if mask[PAY_DEBT]:
                if kind == TURN and asker == BUY:
                    assert not cards(mask), "Debt refuses every card"
                before = g.decision
                g.step(PAY_DEBT)
                assert g.decision == before, "the same decision is asked again"
                if kind == CARD:
                    paid_at_card += 1
                else:
                    paid_at_buy += int(asker == BUY)
                continue
            if kind == TURN and step == 0:
                prefer = [OVERLORD] if asker == BUY else PLAYS + [PLAY_ALL]
                action = next((c for c in prefer if mask[c]), action)
            g.step(action)
        if choices and paid_at_card and paid_at_buy and offered == ALLOWED:
            break
    print(f"overlord_choices={choices} paid_at_card={paid_at_card} paid_at_buy={paid_at_buy}")
    assert choices > 0 and paid_at_card > 0 and paid_at_buy > 0
    assert offered == ALLOWED, "every allowed pile was offered while it had cards"
