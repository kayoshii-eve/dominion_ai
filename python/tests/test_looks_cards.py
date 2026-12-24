"""Cards and Events of Renaissance and Adventures that look, take and lower costs, through ``Game``:
a policy buys and plays them and reaches the decision of each that asks one. Inventor is refused: no
field of a row holds its cost reduction."""

import dominion as dm
import pytest
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

CARDS = ["Mountain Village", "Experiment", "Raze"]
EVENTS = ["Expedition", "Quest", "Scouting Party"]
KINGDOM = CARDS + ["Village", "Throne Room", "Smithy", "Moat", "Militia", "Workshop", "Cellar"]
TURN, CARD = 0, 1
BUY = layout.PHASES.index("buy")
ASKS = ["Mountain Village", "Raze", "Quest", "Scouting Party"]


def test_the_cards_and_events_from_python():
    asked = {dm.card_number(c): 0 for c in ASKS}
    taken = {choice_of(c): 0 for c in CARDS + EVENTS}
    wanted = [choice_of(c) for c in CARDS + EVENTS]
    for seed in range(60):
        g = dm.Game(KINGDOM, seed, landscapes=EVENTS, auto_single=False)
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
            if action in taken:
                taken[action] += 1
            g.step(action)
    print(f"asked={asked} taken={taken}")
    assert all(asked.values()) and all(taken.values())


def test_a_game_with_inventor_is_refused():
    with pytest.raises(ValueError, match="Inventor"):
        dm.Game(["Inventor"] + KINGDOM[1:], 1)
