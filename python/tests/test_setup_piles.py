"""What setup adds: games with Colony and with Spoils are encoded; those with a Bane or with Shelters are
refused by name, for want of a field."""

import dominion as dm
import numpy as np
import pytest
from dominion import layout
from dominion.policies import Uniform

OTHERS = ["Village", "Throne Room", "Smithy", "Moat", "Militia", "Workshop", "Cellar", "Market", "Festival"]


def test_colony_and_a_bandit_camp_are_encoded():
    g = dm.Game(["Bandit Camp"] + OTHERS, 1, colony=True)
    policy = Uniform(1)
    kinds = {dm.card_number(c) for c in ("Bandit Camp", "Spoils", "Platinum", "Colony")}
    for _ in range(300):
        if g.over:
            break
        for viewer in (0, 1):
            row, _ = g.observe(viewer)
            assert kinds <= set(np.asarray(layout.get(row[None], "card")).ravel().tolist())
        g.step(int(policy(None, g.legal_mask()[None])[0]))


@pytest.mark.parametrize(
    ("piles", "given", "named"),
    [
        (["Young Witch"], {"added": {"Young Witch": "Hamlet"}}, "Young Witch"),
        (["Bandit Camp"], {"shelters": True}, "Hovel"),
        (["Young Witch"], {}, "Young Witch"),
    ],
)
def test_a_bane_and_the_shelters_are_refused_by_name(piles, given, named):
    with pytest.raises(ValueError, match=named):
        dm.Game(piles + OTHERS, 1, **given)
