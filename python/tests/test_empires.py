"""City Quarter, Royal Blacksmith, Legionary, Delve, Windfall, Advance and Banquet through ``Game``:
a policy plays the cards and buys the Events. The Empires cards that give victory tokens are refused: a row has no field
for the tokens."""

import pytest

import dominion as dm
from dominion.policies import Uniform, choice_of

KINGDOM = [
    "City Quarter",
    "Royal Blacksmith",
    "Village",
    "Smithy",
    "Market",
    "Festival",
    "Legionary",
    "Workshop",
    "Moat",
    "Militia",
]
EVENTS = ["Delve", "Windfall", "Advance", "Banquet"]


def test_a_game_with_the_cards_and_events_is_played_and_encoded():
    names = ["City Quarter", "Royal Blacksmith", "Legionary", *EVENTS]
    taken = {choice_of(name): 0 for name in names}
    for seed in range(40):
        g = dm.Game(KINGDOM, seed, landscapes=EVENTS)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            action = int(policy(None, g.legal_mask()[None])[0])
            if action in taken:
                taken[action] += 1
            g.step(action)
    assert all(taken.values()), taken


@pytest.mark.parametrize("card", ["Chariot Race", "Sacrifice"])
def test_a_kingdom_card_that_gives_tokens_is_refused(card):
    with pytest.raises(Exception, match="victory tokens"):
        dm.Game([card, *KINGDOM[1:]], 0)


@pytest.mark.parametrize("event", ["Dominate", "Ritual", "Wedding", "Salt the Earth"])
def test_an_event_that_gives_tokens_is_refused(event):
    with pytest.raises(Exception, match="victory tokens"):
        dm.Game(KINGDOM, 0, landscapes=[event])
