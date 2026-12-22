"""Buy rules found by evolution (python/examples/evolve_rules.py), one per solitaire task searched.

A task is a kingdom of ``dominion.solitaire.SETS`` and a goal of ``dominion.evaluate.GOALS``.
``bot_of`` returns its bot (``KeyError`` for a task not searched: goal 5); ``evolved_rules.json``,
beside this module, holds the rules. They live in the package so that whatever evaluates a learner
can load its opponent by task name from an installed ``dominion``.

A ``Genome`` is what the search varies: buy rules read top down, the Actions to play, first to
last, and whether the bot gives up Provinces (``bots.CardAnswers``). Every genome is a valid bot.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from dominion.bots import FixedBot, OwnAtMost, OwnTotalAtLeast, PileAtMost, Rule, View
from dominion.solitaire import GOALS, SETS

__all__ = ["BASIC", "DATA", "Genome", "OwnAtLeast", "bot_of", "genome_of", "load"]

DATA = Path(__file__).with_name("evolved_rules.json")
BASIC = ("Province", "Gold", "Silver", "Duchy", "Estate", "Copper", "Curse")
"""The cards a rule may name in every kingdom."""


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
    gives_up_provinces: bool = True

    def bot(self) -> FixedBot:
        return FixedBot(self.rules, self.plays, self.gives_up_provinces)

    def to_json(self) -> dict:
        buy = [[r.card, [[_NAMES[type(c)], *_fields(c)] for c in r.when]] for r in self.rules]
        kept = {} if self.gives_up_provinces else {"gives_up_provinces": False}
        return {"buy": buy, "play": list(self.plays), **kept}

    @classmethod
    def from_json(cls, data: dict) -> Genome:
        rules = (Rule(card, *(_CONDITIONS[kind](*args) for kind, *args in when)) for card, when in data["buy"])
        return cls(tuple(rules), tuple(data["play"]), data.get("gives_up_provinces", True))

    def cards(self) -> set[str]:
        """The cards the rules can buy."""
        return {r.card for r in self.rules}

    def describe(self) -> str:
        """One line: the buy rules in order, then the play order."""
        buys = (r.card + (f" [{', '.join(map(_describe, r.when))}]" if r.when else "") for r in self.rules)
        plays = f" | play: {', '.join(self.plays)}" if self.plays else ""
        return "; ".join(buys) + plays + ("" if self.gives_up_provinces else " | keeps Provinces")


def load(path: Path = DATA) -> dict[str, dict[int, Genome]]:
    """The rules of a rule file, by kingdom and goal. Raises ``ValueError``, naming the entry, on a
    key the format does not know and on a card that is neither basic nor of the task's kingdom."""
    found: dict[str, dict[int, Genome]] = {}
    for kingdom, goals in json.loads(path.read_text()).items():
        if kingdom not in SETS:
            raise ValueError(f"{path.name}: unknown key {kingdom!r}, not a kingdom of solitaire.SETS")
        found[kingdom] = {}
        for goal, entry in goals.items():
            where = f"{path.name}: {kingdom}, goal {goal}"
            if goal not in map(str, GOALS):
                raise ValueError(f"{where}: unknown key, not a goal of solitaire.GOALS")
            if unknown := sorted(set(entry) - {"buy", "play", "gives_up_provinces"}):
                raise ValueError(f"{where}: unknown keys {unknown}")
            genome = Genome.from_json(entry)
            conditions = (c for r in genome.rules for c in r.when if not isinstance(c, OwnTotalAtLeast))
            named = {*genome.cards(), *genome.plays, *(c.card for c in conditions)}
            if outside := sorted(named - {*BASIC, *SETS[kingdom]}):
                raise ValueError(f"{where}: cards not of this kingdom: {outside}")
            found[kingdom][int(goal)] = genome
    return found


def genome_of(kingdom: str, goal: int) -> Genome:
    """The evolved rules of the task (``kingdom``, a name of ``solitaire.SETS``, and ``goal``)."""
    return load()[kingdom][goal]


def bot_of(kingdom: str, goal: int) -> FixedBot:
    """The bot of ``genome_of``."""
    return genome_of(kingdom, goal).bot()
