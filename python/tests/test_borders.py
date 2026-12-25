"""The cards at the borders of the phases through ``Game``: a policy buys five of them, and Villa, Treasury,
Snowy Village and Donate are refused, as no field of a row holds what a turn remembers of an Event bought,
of a Victory card gained in its Buy phase, or of Actions it no longer gets, or what waits for a next turn."""

import dominion as dm
import pytest
from dominion.policies import PLAY_ALL, Uniform, choice_of

CARDS = ["Wine Merchant", "Fortress", "Shaman", "Animal Fair"]
EVENTS = ["Annex"]
KINGDOM = CARDS + ["Village", "Smithy", "Chapel", "Workshop", "Market", "Festival"]
TURN = 0


def test_the_cards_from_python():
    wanted = [choice_of(c) for c in CARDS + EVENTS]
    taken = dict.fromkeys(wanted, 0)
    for seed in range(60):
        g = dm.Game(KINGDOM, seed, auto_single=False, landscapes=EVENTS)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            _, _, kind, _, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == TURN and step == 0 and seed % 2:
                rarest = sorted(wanted, key=taken.get)
                action = next((c for c in rarest + [PLAY_ALL] if mask[c]), action)
            if action in taken:
                taken[action] += 1
            g.step(action)
        if all(n > 1 for n in taken.values()):
            break
    print(f"taken={taken}")
    assert all(taken.values())


@pytest.mark.parametrize(
    ("card", "field"),
    [("Villa", "an Event bought"), ("Treasury", "a Victory card gained"), ("Snowy Village", "no more Actions")],
)
def test_a_card_whose_turn_no_field_holds_is_refused(card, field):
    with pytest.raises(ValueError, match=f"{card}.*{field}"):
        dm.Game([card] + KINGDOM[1:], 1)


def test_donate_is_refused():
    with pytest.raises(ValueError, match="Donate.*wait for a player's next turn"):
        dm.Game(KINGDOM, 1, landscapes=["Donate"])
