"""What a player has done in the effect that asks, in a row from Python: at each of Pawn's two
questions the row of the player asked holds the modes this game was answered with, and nobody
else's row does. The expected values are kept here, from the answers alone."""

from collections import Counter

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import Uniform, choice_of

KINGDOM = ["Pawn", "Throne Room", "Village", "Festival", "Moat", "Smithy", "Cellar", "Chapel", "Market", "Gardens"]
WANTED = [choice_of(c) for c in ("Throne Room", "Pawn", "Village", "Silver")]
PAWN = dm.card_number("Pawn")


def at(obs, field: str, card: str) -> int:
    return int(layout.get(obs, field)[list(layout.get(obs, "card")).index(dm.card_number(card))])


def test_a_row_holds_the_modes_answered_in_this_effect_and_the_plays_owed():
    seen: Counter[str] = Counter()
    for seed in range(20):
        g, policy = dm.Game(KINGDOM, seed), Uniform(seed)
        first = -1
        while not g.over:
            actor = g.decision[0]
            obs, mask = g.observe(actor)
            action = next((a for a in WANTED if mask[a]), None)
            if action is None:
                action = int(policy(None, mask[None])[0])
            assert not layout.get(g.observe(1 - actor)[0], "answered").any()
            if layout.get(obs, "asker_kind") == 1 and layout.get(obs, "asker") == PAWN:
                step = int(layout.get(obs, "step"))
                want = np.zeros(layout.FIELDS["answered"].shape, np.int64)
                if step == 1:
                    want[first] = 1
                assert (layout.get(obs, "answered") == want).all(), (seed, step, first)
                owed, order = at(obs, "plays_owed", "Pawn"), at(obs, "owed_at", "Pawn")
                assert owed <= 1 and order & 1 == owed
                seen[f"step {step}, {owed} owed"] += 1
                first = action
            g.step(action)
    assert all(seen[f"step {s}, {n} owed"] > 0 for s in (0, 1) for n in (0, 1)), seen
