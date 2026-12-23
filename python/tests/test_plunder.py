"""Kingdoms with Plunder cards from Python: games are played to the end, the cards of each kingdom
taken first where they are offered, and every decision's row is encoded."""

import pytest

import dominion as dm
from dominion import layout
from dominion.policies import Uniform, choice_of

KINGDOMS = {
    "treasures": ["Silver Mine", "Tools", "Pendant", "Crucible", "Figurine", "King's Cache", "Rope",
                  "Village", "Smithy", "Moat"],
    "actions": ["Pilgrim", "Maroon", "Swamp Shacks", "First Mate", "Longship", "Enlarge", "Village",
                "Smithy", "Militia", "Moat"],
}


@pytest.mark.parametrize("name", sorted(KINGDOMS))
def test_games_of_the_kingdom_are_encoded_and_played_to_the_end(name):
    kingdom = KINGDOMS[name]
    wanted = [choice_of(c) for c in kingdom]
    for seed in range(8):
        game, policy = dm.Game(kingdom, seed), Uniform(seed)
        row = game.observe(game.decision[0])[0]
        assert set(kingdom) <= {dm.card_name(int(c)) for c in layout.get(row, "card") if c >= 0}
        for _ in range(20_000):
            if game.over:
                break
            game.observe(game.decision[0])
            mask = game.legal_mask()
            offered = [w for w in wanted if mask[w]]
            if offered and policy.rng.random() < 0.8:
                game.step(offered[int(policy.rng.integers(len(offered)))])
            else:
                game.step(int(policy(None, mask[None])[0]))
        assert game.over
