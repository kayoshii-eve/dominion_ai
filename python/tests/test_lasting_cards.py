"""The cards whose effect outlives the turn: the engine runs them, a row has no field for it."""

import dominion as dm
import pytest

FILL = ["Village", "Smithy", "Market", "Festival", "Laboratory", "Workshop", "Chapel", "Cellar", "Moat"]


@pytest.mark.parametrize(
    "card",
    [
        "Hireling",
        "Samurai",
        "Abundance",
        "Secluded Shrine",
        "Monkey",
        "Guardian",
        "Haunted Woods",
        "Corsair",
        "Frigate",
    ],
)
def test_a_game_with_the_card_is_refused(card):
    with pytest.raises(ValueError, match=card):
        dm.Game(kingdom=[card, *FILL], seed=1)


def test_a_game_with_road_network_is_refused():
    with pytest.raises(ValueError, match="Road Network"):
        dm.Game(kingdom=["Gardens", *FILL], landscapes=["Road Network"], seed=1)
