"""The cards that use the card just gained through ``Game``: a policy buys and plays Ghost Town and
Night Watchman; the others are refused, as no field of a row holds the effects that act on each
gain of the turn."""

import pytest

import dominion as dm
from dominion.policies import PLAY_ALL, Uniform, choice_of

CARDS = ["Ghost Town", "Night Watchman"]
KINGDOM = CARDS + ["Village", "Smithy", "Chapel", "Workshop", "Market", "Militia", "Moat", "Cellar"]
TURN = 0


def test_the_cards_from_python():
    wanted = [choice_of(c) for c in CARDS]
    taken = {c: 0 for c in wanted}
    for seed in range(40):
        g = dm.Game(KINGDOM, seed, auto_single=False)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            _, _, kind, _, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == TURN and step == 0:
                action = next((c for c in wanted + [PLAY_ALL] if mask[c]), action) if seed % 2 else action
            if action in taken:
                taken[action] += 1
            g.step(action)
        if all(n > 1 for n in taken.values()):
            break
    print(f"taken={taken}")
    assert all(taken.values())


@pytest.mark.parametrize("card", ["Tracker", "Tiara"])
def test_a_game_with_an_effect_on_each_gain_is_refused(card):
    with pytest.raises(ValueError, match=card):
        dm.Game([card] + KINGDOM[1:], 1)


@pytest.mark.parametrize("landscape", ["Way of the Seal", "Travelling Fair"])
def test_a_game_with_such_a_landscape_is_refused(landscape):
    with pytest.raises(ValueError, match=landscape):
        dm.Game(KINGDOM, 1, landscapes=[landscape])
