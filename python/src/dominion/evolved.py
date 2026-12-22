"""Buy rules found by evolution (python/examples/evolve_rules.py), one per solitaire task.

A task is a kingdom of ``dominion.solitaire.SETS`` and a goal of ``dominion.evaluate.GOALS``.
``bot_of`` returns its bot; ``evolved_rules.json``, beside this module, holds the rules. They
live in the package so that whatever evaluates a learner can load its opponent by task name
from an installed ``dominion``.

A ``Genome`` is what the search varies: buy rules read top down and the Actions to play, first
to last. Every genome is a valid bot.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from dominion.bots import FixedBot, OwnAtMost, OwnTotalAtLeast, PileAtMost, Rule, View

__all__ = ["DATA", "Genome", "OwnAtLeast", "bot_of", "genome_of"]

DATA = Path(__file__).with_name("evolved_rules.json")


@dataclass(frozen=True)
class OwnAtLeast:
    """The viewer owns at least ``n`` copies of ``card``."""

    card: str
    n: int

    def holds(self, view: View) -> np.ndarray:
        return view.own_count(self.card) >= self.n


_CONDITIONS = {
    "pile_at_most": PileAtMost,
    "own_at_most": OwnAtMost,
    "own_at_least": OwnAtLeast,
    "deck_at_least": OwnTotalAtLeast,
}
_NAMES = {cls: name for name, cls in _CONDITIONS.items()}


def _fields(condition: object) -> list:
    return [condition.n] if isinstance(condition, OwnTotalAtLeast) else [condition.card, condition.n]


def _describe(condition: object) -> str:
    match condition:
        case PileAtMost(card, n):
            return f"{card} pile<={n}"
        case OwnAtMost(card, n):
            return f"own {card}<={n}"
        case OwnAtLeast(card, n):
            return f"own {card}>={n}"
        case OwnTotalAtLeast(n):
            return f"deck>={n}"
    raise TypeError(condition)


@dataclass(frozen=True)
class Genome:
    rules: tuple[Rule, ...]
    plays: tuple[str, ...] = ()

    def bot(self) -> FixedBot:
        return FixedBot(self.rules, self.plays)

    def to_json(self) -> dict:
        buy = [[r.card, [[_NAMES[type(c)], *_fields(c)] for c in r.when]] for r in self.rules]
        return {"buy": buy, "play": list(self.plays)}

    @classmethod
    def from_json(cls, data: dict) -> Genome:
        rules = (Rule(card, *(_CONDITIONS[kind](*args) for kind, *args in when)) for card, when in data["buy"])
        return cls(tuple(rules), tuple(data["play"]))

    def cards(self) -> set[str]:
        """The cards the rules can buy."""
        return {r.card for r in self.rules}

    def describe(self) -> str:
        """One line: the buy rules in order, then the play order."""
        buys = (r.card + (f" [{', '.join(map(_describe, r.when))}]" if r.when else "") for r in self.rules)
        return "; ".join(buys) + (f" | play: {', '.join(self.plays)}" if self.plays else "")


def genome_of(kingdom: str, goal: int) -> Genome:
    """The evolved rules of the task (``kingdom``, a name of ``solitaire.SETS``, and ``goal``)."""
    return Genome.from_json(json.loads(DATA.read_text())[kingdom][str(goal)])


def bot_of(kingdom: str, goal: int) -> FixedBot:
    """The bot of ``genome_of``."""
    return genome_of(kingdom, goal).bot()
