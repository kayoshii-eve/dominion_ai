"""Two reference policies that read only ``obs`` and ``mask``, with NumPy alone."""

from __future__ import annotations

import numpy as np

from dominion._core import FIRST_CARD, STOP, card_number
from dominion.layout import FIELDS, PHASES

PLAY_ALL = 0
"""Mode 0 of the Treasure decision plays every Treasure that may be played at once (Q-0006)."""

# The binding exports STOP and FIRST_CARD but not these modes: they are the Rust constants
# `Choice::PAY_DEBT`, `SPEND_COFFERS` and `SPEND_VILLAGER` (engine/src/decision.rs), written out
# here.
SPEND_VILLAGER = 5
"""Returns one Villagers for an Action, at the Action phase's decision; at a card's decision the
same mode is the card's own answer."""
SPEND_COFFERS = 6
"""Returns one Coffers for a coin at any decision of the turn's player."""
PAY_DEBT = 7
"""The last mode pays off one Debt at any decision of the turn's player (Q-0021); no decision
uses it for anything else."""

_ASKER_KIND = FIELDS["asker_kind"].offset
_ASKER = FIELDS["asker"].offset
_STEP = FIELDS["step"].offset


def choice_of(card: str) -> int:
    """The action index that names ``card``."""
    return FIRST_CARD + card_number(card)


class Uniform:
    """Every legal entry equally likely."""

    def __init__(self, seed: int):
        self.rng = np.random.default_rng(seed)

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        keys = self.rng.random(mask.shape)
        keys[~mask] = -1.0
        return keys.argmax(axis=1)


class BigMoney:
    """Buys Province, else Gold, else Silver, else nothing; plays every Treasure at once; plays
    no Action. Other decisions (a discard to Militia, a reaction) are uniform."""

    BUYS = ("Province", "Gold", "Silver")

    def __init__(self, seed: int):
        self.uniform = Uniform(seed)
        self.buys = [choice_of(c) for c in self.BUYS]

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = self.uniform(obs, mask)
        turn = (obs[:, _ASKER_KIND] == 0) & (obs[:, _STEP] == 0)
        phase = obs[:, _ASKER]
        stop = mask[:, STOP]
        actions[turn & (phase == PHASES.index("action")) & stop] = STOP
        treasure = turn & (phase == PHASES.index("treasure"))
        actions[treasure & stop] = STOP
        actions[treasure & mask[:, PLAY_ALL]] = PLAY_ALL
        buy = turn & (phase == PHASES.index("buy"))
        chosen = np.zeros(len(mask), np.bool_)
        for c in self.buys:
            take = buy & ~chosen & mask[:, c]
            actions[take] = c
            chosen |= take
        actions[buy & ~chosen & stop] = STOP
        return actions
