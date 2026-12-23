"""The self-play loop both ways share (docs/design/selfplay-base.md, section 3). NumPy only.

The loop asks a ``Player`` at every decision of both seats and writes down what it answered. Way A's
player samples from the network and way B's searches; the loop, the opponents, the ends of games and
the record are the same, so a difference between A and B is a difference of the player and the
learner.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from enum import Enum
from typing import NamedTuple, Protocol

import numpy as np

from dominion import Game
from dominion.selfplay.kingdoms import Kingdom
from dominion.selfplay.tokens import Tokens

TURN_CAP = 100
"""Turns of both seats together after which a training game is cut and the points decide it."""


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


class Seat(Enum):
    """Who sits across from the learner. The learner's own decisions are the only ones learned from."""

    SELF = "self"  # the learner on both seats: both are learned from
    PAST = "past"  # a frozen earlier learner
    BOT = "bot"  # a fixed bot


@dataclass(frozen=True)
class Opponents:
    """The share of games against each; they sum to 1."""

    self_play: float = 0.8
    past: float = 0.2
    bot: float = 0.0


@dataclass(frozen=True)
class Situation:
    """A kind of position a game can be started from again (way A): ``name`` for reports."""

    name: str


@dataclass(frozen=True)
class Start:
    """Where a game starts: the setup of ``kingdom``, or ``position``, a kept copy of a game at a
    decision. The cards ``position``'s deciding player cannot see are dealt again."""

    kingdom: Kingdom
    situation: Situation | None = None
    position: Game | None = None


class Starts(Protocol):
    """Chooses where each game starts and is told how it ended. Way B's always answers with a new
    game; way A's keeps the positions often lost."""

    def next(self) -> Start: ...

    def ended(self, start: Start, result: Sequence[int]) -> None:
        """``result`` is 1, 0 or -1 by seat."""
        ...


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


class Collector(Protocol):
    def collect(self, player: Player, decisions: int) -> Decisions:
        """Plays until at least ``decisions`` of the learner's decisions are in finished games. Games
        still running stay and are finished by the next call, so none is dropped for its length."""
        ...
