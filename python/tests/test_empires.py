"""City Quarter, Royal Blacksmith, Legionary, Delve, Windfall, Advance and Banquet through ``Game``:
a policy plays the cards and buys the Events. The Empires cards that give victory tokens are refused: a row has no field
for the tokens."""

import pytest

import dominion as dm
from dominion import layout
from dominion._core import card_number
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


@pytest.mark.parametrize(
    "landmarks",
    [
        ["Bandit Fort", "Fountain", "Keep", "Museum", "Orchard"],
        ["Palace", "Tower", "Triumphal Arch", "Wall", "Wolf Den"],
    ],
)
def test_a_game_with_the_scoring_landmarks_is_played_and_encoded(landmarks):
    g = dm.Game(KINGDOM, 0, landscapes=landmarks)
    policy = Uniform(0)
    for _ in range(20000):
        if g.over:
            break
        g.step(int(policy(None, g.legal_mask()[None])[0]))
    assert g.over
    for viewer in (0, 1):
        row = g.observe(viewer)[0]
        named = [n for n in layout.get(row, "landscapes") if n >= 0]
        assert sorted(named) == sorted(card_number(name) for name in landmarks)


@pytest.mark.parametrize("pile", ["Settlers", "Patrician", "Battle Plan", "Humble Castle", "Dame Anna", "Cultist"])
def test_a_pile_of_several_kinds_is_refused(pile):
    with pytest.raises(Exception, match=f"{pile}.*the order of a pile of several kinds"):
        dm.Game([pile, *KINGDOM[1:]], 0)


@pytest.mark.parametrize("pile", ["Cultist", "Dame Anna"])
def test_battle_plan_is_refused_beside_a_shuffled_pile(pile):
    with pytest.raises(Exception, match=f"Battle Plan beside {pile}"):
        dm.Game(["Battle Plan", pile, *KINGDOM[2:]], 0)


def test_a_pile_of_several_kinds_goes_by_its_first_card():
    with pytest.raises(Exception, match="Bustling Village"):
        dm.Game(["Bustling Village", *KINGDOM[1:]], 0)


def test_obelisk_is_refused():
    with pytest.raises(Exception, match="Obelisk's pile"):
        dm.Game(KINGDOM, 0, landscapes=["Obelisk"])
