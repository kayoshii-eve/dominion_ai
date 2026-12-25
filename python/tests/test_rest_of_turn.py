"""The cards of Debt and of the rest of the turn through ``Game``: a policy plays and buys them.
Galleria, Groundskeeper and Asceticism are refused: a row holds no victory tokens, no effect that
acts on each gain and no number agreed to so far."""

import pytest

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

CARDS = ["Litter", "Change", "Snake Witch", "Capital City"]
KINGDOM = CARDS + ["Village", "Throne Room", "Smithy", "Moat", "Market", "Workshop"]
EVENTS = ["Credit", "Practice"]
TURN = 0
BUY = layout.PHASES.index("buy")


def test_a_game_with_the_cards_is_played_and_encoded():
    taken = {choice_of(name): 0 for name in CARDS + EVENTS}
    owed = 0
    for seed in range(40):
        g = dm.Game(KINGDOM, seed, landscapes=EVENTS)
        policy = Uniform(seed)
        for _ in range(3000):
            if g.over:
                break
            mask = g.legal_mask()
            _, _, kind, asker, step = g.decision
            action = int(policy(None, mask[None])[0])
            if kind == TURN and step == 0:
                wanted = sorted((n, a) for a, n in taken.items() if mask[a] and n < 3)
                if wanted:
                    action = wanted[0][1]
                    taken[action] += 1
                elif asker == BUY and mask[PLAY_ALL]:
                    action = PLAY_ALL
            g.step(action)
            owed += int(layout.get(g.observe(0)[0], "debt").any())
    assert all(taken.values()), taken
    assert owed


@pytest.mark.parametrize(
    ("kingdom", "events", "why"),
    [
        (["Galleria"] + KINGDOM[1:], [], "each gain"),
        (["Groundskeeper"] + KINGDOM[1:], [], "victory tokens"),
        (KINGDOM, ["Asceticism"], "agreed"),
    ],
)
def test_what_a_row_cannot_say_is_refused(kingdom, events, why):
    with pytest.raises(Exception, match=why):
        dm.Game(kingdom, 0, landscapes=events)
