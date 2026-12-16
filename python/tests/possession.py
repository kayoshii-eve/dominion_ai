"""A kingdom with Possession and Outpost, a policy that buys and plays them, and how a row shows
a possessed turn: the tests of possessed and extra turns share them."""

import numpy as np

from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = ["Possession", "Outpost", "Caravan", "Village", "Smithy", "Militia", "Moat", "Market", "Laboratory", "Festival"]


class Possessor:
    """Plays Possession, else Outpost, where it can; plays every Treasure; buys Possession, else
    Province, Gold, Outpost, Potion, Silver; reads only ``obs`` and ``mask``, uniform elsewhere."""

    PLAYS = ("Possession", "Outpost")
    BUYS = ("Possession", "Province", "Gold", "Outpost", "Potion", "Silver")

    def __init__(self, seed: int):
        self.uniform = Uniform(seed)
        self.plays = [choice_of(c) for c in self.PLAYS]
        self.buys = [choice_of(c) for c in self.BUYS]

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = self.uniform(obs, mask)
        turn = (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "step") == 0)
        phase = layout.get(obs, "asker")
        for name, choices in (("action", self.plays), ("buy", self.buys)):
            chosen = np.zeros(len(mask), np.bool_)
            for c in choices:
                take = turn & (phase == layout.PHASES.index(name)) & ~chosen & mask[:, c]
                actions[take] = c
                chosen |= take
        treasure = turn & (phase == layout.PHASES.index("treasure")) & mask[:, PLAY_ALL]
        actions[treasure] = PLAY_ALL
        return actions


def possessed(obs: np.ndarray) -> np.ndarray:
    """Rows a policy can tell are in a possessed turn: the decision belongs to the turn's player
    and another player makes it. A possessed turn's decisions in which the possessor answers an
    attack on itself look like any attack and are not counted."""
    actor = layout.get(obs, "actor")
    return (actor != layout.get(obs, "turn_player")) & (layout.get(obs, "subject") == layout.get(obs, "turn_player"))
