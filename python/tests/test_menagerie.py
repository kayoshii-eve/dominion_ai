"""The Menagerie cards through the Python handle: a game with them is played to the end and every
row is encoded, the Horse pile beside the Supply has a kind slot, and the six new cards are all played."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import Uniform, choice_of

NEW = ["Supplies", "Groom", "Scrap", "Hunting Lodge", "Paddock", "Barge"]
KINGDOM = NEW + ["Village", "Smithy", "Market", "Throne Room"]


def test_games_with_the_menagerie_cards_are_encoded_to_their_end():
    """Over seeds 1 to 20, uniform answers that play a new card when one can be played and buy the
    new card bought least so far, so that the cheap ones do not take every buy. Each new card is
    played at some decision, and each row has the Horse's kind slot."""
    horse = dm.card_number("Horse")
    new = {choice_of(c): c for c in NEW}
    played: set[str] = set()
    bought = dict.fromkeys(new, 0)
    for seed in range(1, 21):
        g, rng = dm.Game(KINGDOM, seed), Uniform(seed)
        for _ in range(4000):
            if g.over:
                break
            actor, _, kind, asker, _ = g.decision
            obs, mask = g.observe(actor)
            assert np.count_nonzero(layout.get(obs, "card") == horse) == 1
            choice = int(rng(None, mask[None])[0])
            phase = layout.PHASES[asker] if kind == 0 else None
            if phase in ("action", "treasure"):
                choice = next((c for c in new if mask[c]), choice)
                if choice in new:
                    played.add(new[choice])
            elif phase == "buy":
                choice = min((c for c in new if mask[c]), key=bought.get, default=choice)
                if choice in new:
                    bought[choice] += 1
            g.step(choice)
        assert g.over
    assert played == set(NEW)
