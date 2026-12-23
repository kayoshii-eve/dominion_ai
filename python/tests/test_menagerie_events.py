"""Menagerie's Events through ``Game``: a policy buys each and answers its decisions. Desperation
is refused: a row does not say whether it was bought this turn."""

import pytest

import dominion as dm
from dominion.policies import Uniform, choice_of

KINGDOM = [
    "Village",
    "Smithy",
    "Market",
    "Festival",
    "Laboratory",
    "Workshop",
    "Throne Room",
    "Moat",
    "Militia",
    "Chapel",
]
EVENTS = [
    ["Ride", "Stampede", "Bargain", "Alliance", "Toil"],
    ["Demand", "Gamble", "March", "Enhance", "Populate"],
]


@pytest.mark.parametrize("events", EVENTS)
def test_a_game_with_the_events_is_played_and_encoded(events):
    taken = {choice_of(name): 0 for name in events}
    gold = choice_of("Gold")
    for seed in range(40):
        g = dm.Game(KINGDOM, seed, landscapes=events)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            wanted = sorted((n, a) for a, n in taken.items() if mask[a] and n < 3)
            if wanted:
                action = wanted[0][1]
                taken[action] += 1
            elif mask[gold]:
                action = gold
            else:
                action = int(policy(None, mask[None])[0])
            g.step(action)
    assert all(taken.values()), taken


def test_desperation_is_refused():
    with pytest.raises(Exception, match="bought this turn"):
        dm.Game(KINGDOM, 0, landscapes=["Desperation"])
