"""The cards that play a card again, or from the deck, are refused by ``Game``: no field of a row holds what
waits below a play of Procession or which card a Specialist asks about, and rows are not checked with the
Actions that Crown and Crystal Ball play in the Buy phase."""

import dominion as dm
import pytest

OTHERS = ["Village", "Throne Room", "Smithy", "Moat", "Militia", "Workshop", "Cellar", "Market", "Festival"]


@pytest.mark.parametrize("card", ["Crown", "Procession", "Crystal Ball", "Specialist"])
def test_a_card_that_plays_again_or_from_the_deck_is_refused(card):
    with pytest.raises(ValueError, match=card):
        dm.Game([card] + OTHERS, 1)
