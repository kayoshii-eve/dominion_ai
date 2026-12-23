"""The self-play loop both ways share (docs/design/selfplay-base.md, section 3). NumPy only.

The loop asks a ``Player`` at every decision of both seats and writes down what it answered. Way A's
player samples from the network and way B's searches; the loop, the opponents, the ends of games and
the record are the same, so a difference between A and B is a difference of the player and the
learner.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import NamedTuple, Protocol

import numpy as np

from dominion import Game
from dominion.selfplay.kingdoms import Kingdom
from dominion.selfplay.tokens import Tokens

TURN_CAP = 200
"""Turns of both seats together after which a training game is cut and the points decide it."""

TURN_DECISIONS = 1000
"""Decisions of both seats inside one turn after which a game is stopped: it is no result and teaches
nothing, and it is kept to be looked at (``Stopped``)."""

LAPS = 3
"""Laps ahead that ``Plans`` tells: the next one, the one after it, and the third."""

LAP_COINS = (3, 4, 5, 6, 7, 8, 9, 11, 13, 16)
"""Where the classes of the coins of a turn begin, after the class below 3."""

LAP_PLANS = {"reached": 3, "production": (len(LAP_COINS) + 1) * 9, "drawn": 6, "whole_deck": 2, "stuck": 4}
GAME_PLANS = {"ends_by": 3, "turns_left": 10}
CARD_PLANS = {"lap_gains": 3, "final": 8}
"""The labels of ``Plans`` with the classes of each: one a lap ahead, one a decision, one a card token."""

MARGINS = 13
"""Classes of the points at the end less the other player's."""


class Roots(Protocol):
    """What a search may ask of the rows it answers: ``dominion.VecEnv.sample_game``, which deals the
    cards the deciding player cannot see."""

    def sample_game(self, i: int, seed: int) -> Game: ...


class Answer(NamedTuple):
    """A player's answers to ``n`` decisions, over the columns of ``Tokens.action``."""

    column: np.ndarray  # (n,) int64, the action taken
    policy: np.ndarray  # (n, a) float32, A: what it was sampled from; B: the visit shares, the target
    value: np.ndarray  # (n,) float32, in -1..1 for the deciding player


class Player(Protocol):
    def answer(self, tokens: Tokens, rows: np.ndarray, roots: Roots) -> Answer:
        """Answers ``tokens``; decision ``j`` is row ``rows[j]`` of ``roots``. ``roots`` is for a search
        alone, never read by way A."""
        ...


@dataclass(frozen=True)
class Opponents:
    """The share of games against each kind of opponent; they sum to 1. The learner's own decisions
    are the only ones learned from: both seats' in ``self_play``, one seat's against ``past``, a
    frozen earlier learner. The fixed bots are never trained against, so they stay a measure."""

    self_play: float = 0.8
    past: float = 0.2


@dataclass(frozen=True)
class Start:
    """Where a game starts: the setup of ``kingdom``, or (way A) ``position``, a kept copy of a game at
    a decision of the kind named ``situation``. The cards ``position``'s deciding player cannot see are dealt again."""

    kingdom: Kingdom
    situation: str | None = None
    position: Game | None = None


class Starts(Protocol):
    """Chooses where each game starts and is told how it ended. Way B's always answers with a new
    game; way A's keeps the positions often lost."""

    def next(self) -> Start: ...

    def ended(self, start: Start, result: Sequence[int]) -> None:
        """``result`` is 1, 0 or -1 by seat."""
        ...


class Plans(NamedTuple):
    """What came of ``n`` decisions, read off the record of their finished games (section 2.2 of the design
    defines each class). The network predicts it as distributions; it is no reward, and nothing in it
    says what is good. -1 where there is nothing to predict."""

    reached: np.ndarray  # (n, LAPS) int64: the game ended before the lap, inside it, or after it
    production: np.ndarray  # (n, LAPS) int64: coins, buys and gains by effects of its best turn, as one class
    drawn: np.ndarray  # (n, LAPS) int64: most cards drawn in one of its turns
    whole_deck: np.ndarray  # (n, LAPS) int64: 1 when a turn had the whole deck in hand and play
    stuck: np.ndarray  # (n, LAPS) int64: most Action cards left in hand without an Action to play them
    lap_gains: np.ndarray  # (n, k) int64: cards of the kind gained in the next lap
    ends_by: np.ndarray  # (n,) int64: Provinces, three piles, or the turn cap
    turns_left: np.ndarray  # (n,) int64: own turns from this decision to the end
    final: np.ndarray  # (n, k) int64: own cards of the kind at the end


@dataclass(frozen=True)
class Stopped:
    """A game that reached ``TURN_DECISIONS``: ``Start``, its seed and every action from there play it again."""

    start: Start
    seed: int
    actions: tuple[int, ...]


class Decisions(NamedTuple):
    """The learner's decisions of whole games, each game's in order, seat by seat. Both learners read
    this and nothing else."""

    tokens: Tokens
    column: np.ndarray  # (n,) int64
    policy: np.ndarray  # (n, a) float32, as ``Answer.policy``
    value: np.ndarray  # (n,) float32, as ``Answer.value``
    game: np.ndarray  # (n,) int64
    seat: np.ndarray  # (n,) uint8
    result: np.ndarray  # (n,) float32, 1 win, 0 tie, -1 loss of the deciding player at the end
    margin: np.ndarray  # (n,) float32, own points less the other's at the end
    capped: np.ndarray  # (n,) bool, the game was cut at the turn cap and scored there
    plans: Plans


class Collector(Protocol):
    stopped: list[Stopped]

    def collect(self, player: Player, decisions: int) -> Decisions:
        """Plays until at least ``decisions`` of the learner's decisions are in finished games. Games
        still running stay and are finished by the next call, so none is dropped for its length."""
        ...
