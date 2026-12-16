"""A kingdom with Possession and Outpost, a policy that buys and plays them, and how a row shows
a possessed turn: the tests of possessed and extra turns share them."""

import re

import numpy as np

from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = ["Possession", "Outpost", "Caravan", "Village", "Smithy", "Militia", "Moat", "Market", "Laboratory", "Festival"]
ATTACKS = ["Possession", "Outpost", "Militia", "Moat", "Bureaucrat", "Bandit", "Witch", "Sentry", "Library", "Harbinger"]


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


class AttackBuyer(Possessor):
    """``Possessor`` that also plays attacks and, instead of a Potion, buys one when it offers one
    (Militia, Bureaucrat or Witch, four times in ten), so that the possessor is attacked in a
    possessed turn and answers for itself there."""

    ATTACKS = ("Militia", "Bureaucrat", "Witch")
    PLAYS = ("Possession", "Outpost", *ATTACKS)

    def __init__(self, seed: int):
        super().__init__(seed)
        self.attacks = [choice_of(c) for c in self.ATTACKS]
        self.potion = choice_of("Potion")

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = super().__call__(obs, mask)
        instead = (actions == self.potion) & (self.uniform.rng.random(len(mask)) < 0.4)
        for c in self.attacks:
            take = instead & mask[:, c]
            actions[take] = c
            instead &= ~take
        return actions


def possessed(obs: np.ndarray) -> np.ndarray:
    """Rows a policy can tell are in a possessed turn: the decision belongs to the turn's player
    and another player makes it. A possessed turn's decisions in which the possessor answers an
    attack on itself look like any attack and are not counted."""
    actor = layout.get(obs, "actor")
    return (actor != layout.get(obs, "turn_player")) & (layout.get(obs, "subject") == layout.get(obs, "turn_player"))


NORMAL, OUTPOST, POSSESSED = 0, 1, 2
_KIND = re.compile(r"turn: Turn \{.*?kind: (Normal|Outpost|Possessed),", re.DOTALL)


class TurnKinds:
    """The kind of the turn each row of a batch is in (``NORMAL``, ``OUTPOST`` or ``POSSESSED``).
    A row does not carry it, so it is read from the true state through ``VecEnv.debug_true_state``
    (a developer's handle, never a policy's), once per game and turn number: every turn takes a
    number and keeps its kind. Make a new one after every ``env.reset``, which replays games
    with the same numbers. A row that ``possessed`` finds must be in a possessed turn; the rows
    it cannot find, where the possessor answers an attack on itself, are found here."""

    def __init__(self, env):
        self.env, self.known = env, {}

    def of(self, batch) -> np.ndarray:
        numbers = layout.get(batch.obs, "turn_number")
        kinds = np.empty(len(batch.game), np.int8)
        for i, (game, number) in enumerate(zip(batch.game.tolist(), numbers.tolist())):
            if (game, number) not in self.known:
                kind = _KIND.search(self.env.debug_true_state(i))
                assert kind, "the true state names the kind of its turn"
                self.known[game, number] = ("Normal", "Outpost", "Possessed").index(kind.group(1))
            kinds[i] = self.known[game, number]
        assert (kinds[possessed(batch.obs)] == POSSESSED).all(), "a row that shows a possessed turn is in one"
        return kinds
