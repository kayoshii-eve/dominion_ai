"""Batched self-play and single-game search over the Dominion research engine.

A policy receives two arrays per decision, both built from the deciding player's own
observation: ``obs`` (``OBS_LEN`` int16, laid out by ``dominion.layout``) and ``mask``
(``ACTIONS`` bool, the legal entries of the action space). It answers with action indices.
Nothing else from the engine reaches it. The design is ``docs/design/batch-and-python.md``.
"""

from dominion._core import (
    ACTIONS,
    DECK,
    ENCODING_VERSION,
    FIRST_CARD,
    KINDS,
    LEGAL_MAX,
    OBS_LEN,
    STOP,
    Game,
    GameOverError,
    IllegalActionError,
    card_name,
    card_number,
    game_seeds,
    kingdom_cards,
)
from dominion.agents import Tally, act, join, play, split
from dominion.batch import Batch, VecEnv

for _error in (GameOverError, IllegalActionError):
    _error.__module__ = "dominion"

__all__ = [
    "ACTIONS",
    "DECK",
    "ENCODING_VERSION",
    "FIRST_CARD",
    "KINDS",
    "LEGAL_MAX",
    "OBS_LEN",
    "STOP",
    "Batch",
    "Game",
    "GameOverError",
    "IllegalActionError",
    "Tally",
    "VecEnv",
    "act",
    "card_name",
    "card_number",
    "game_seeds",
    "join",
    "kingdom_cards",
    "play",
    "split",
]
