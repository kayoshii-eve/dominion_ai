"""A kingdom with Possession and Outpost, a policy that buys and plays them, and how a row shows
a possessed turn: the tests of possessed and extra turns share them."""

import re
from collections import Counter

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
        return self.prefer(obs, mask, self.uniform(obs, mask))

    def prefer(self, obs: np.ndarray, mask: np.ndarray, actions: np.ndarray) -> np.ndarray:
        """``actions`` with the plays and buys this policy prefers put in where a row allows them,
        so a caller that draws the other answers itself (one stream per game) can use it."""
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


class NeverEnds(Possessor):
    """``Possessor`` that never buys a Province, so that a game with its extra turns ends only at
    the turn limit."""

    BUYS = ("Possession", "Gold", "Outpost", "Potion", "Silver")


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

    def prefer(self, obs: np.ndarray, mask: np.ndarray, actions: np.ndarray) -> np.ndarray:
        actions = super().prefer(obs, mask, actions)
        instead = (actions == self.potion) & (self.uniform.rng.random(len(mask)) < 0.4)
        for c in self.attacks:
            take = instead & mask[:, c]
            actions[take] = c
            instead &= ~take
        return actions


SCENARIOS = {"possession": (KINGDOM, Possessor), "attacks": (ATTACKS, AttackBuyer)}
"""Kingdoms that always hold Possession and Outpost and the policy that plays them: the second
makes the possessor answer an attack on itself inside a possessed turn."""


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
    A row says it in ``turn_kind``; as a check that does not rest on the encoding, it is read here
    from the true state through ``VecEnv.debug_true_state`` (a developer's handle, never a
    policy's), once per game and turn number: every turn takes a
    number and keeps its kind. The read is skipped, as too slow to repeat for every turn, where
    the rows alone settle it: a turn whose player decides and whose previous turn (the number
    before) was the other player's is a normal turn, since a possessed turn is decided by the
    other player and an Outpost turn follows its player's own turn. ``checking=True`` reads the
    state for every turn instead. Make a new one after every ``env.reset``, which replays games
    with the same numbers. A row that ``possessed`` finds must be in a possessed turn; the rows
    it cannot find, where the possessor answers an attack on itself, are found here."""

    def __init__(self, env, checking: bool = False):
        self.env, self.checking, self.known, self.last = env, checking, {}, {}

    def of(self, batch) -> np.ndarray:
        numbers, players = layout.get(batch.obs, "turn_number"), layout.get(batch.obs, "turn_player")
        deciders = layout.get(batch.obs, "actor")
        kinds = np.empty(len(batch.game), np.int8)
        for i, (game, number, player, decider) in enumerate(
            zip(batch.game.tolist(), numbers.tolist(), players.tolist(), deciders.tolist())
        ):
            if (game, number) not in self.known:
                before = self.last.get(game)
                if not self.checking and decider == player and before is not None and before == (number - 1, 1 - player):
                    self.known[game, number] = NORMAL
                else:
                    kind = _KIND.search(self.env.debug_true_state(i))
                    assert kind, "the true state names the kind of its turn"
                    self.known[game, number] = ("Normal", "Outpost", "Possessed").index(kind.group(1))
                self.last[game] = (number, player)
            kinds[i] = self.known[game, number]
        assert (kinds[possessed(batch.obs)] == POSSESSED).all(), "a row that shows a possessed turn is in one"
        return kinds


class Reach:
    """What a test looked at: the rows it was shown, by the turn they are in. A test that says it
    checks rows of possessed and Outpost turns ends with ``need``, so that it cannot pass without
    having reached them."""

    def __init__(self, env):
        self.kinds, self.rows = TurnKinds(env), Counter()

    def see(self, batch) -> np.ndarray:
        kinds = self.kinds.of(batch)
        self.rows["rows"] += len(kinds)
        self.rows["outpost"] += int((kinds == OUTPOST).sum())
        self.rows["possessed"] += int((kinds == POSSESSED).sum())
        return kinds

    def need(self, label: str, possessed: int, outpost: int) -> None:
        print(f"{label}: {dict(self.rows)}")
        assert self.rows["possessed"] > possessed and self.rows["outpost"] > outpost, dict(self.rows)
