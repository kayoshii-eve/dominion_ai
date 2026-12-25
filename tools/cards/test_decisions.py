#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Tests of decisions.py: what a card added to the engine must bring with it, on the real tables."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import decisions as d  # noqa: E402

FOLDER = d.ROOT / "data/decisions"
NO_PAUSE = "frames!(X => enum Frame {});"


class Accepting(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tables, _ = d.load(d.ROOT)
        cls.together = d.read_tsv(FOLDER / "together.tsv", d.TOGETHER_COLUMNS)
        cls.lines = d.read_tsv(FOLDER / "engine.tsv", d.ENGINE_COLUMNS)
        cls.built, cls.turn = d.engine(d.ROOT)

    def found(self, add: dict[str, str] | None = None, lines: list[dict[str, str]] | None = None) -> set[str]:
        """What the check says more than on the repository as it is."""
        def run(built, lines):
            return set(d.engine_problems(self.tables, self.together, lines, built, self.turn))
        return run(self.built | (add or {}), self.lines if lines is None else lines) - run(self.built, self.lines)

    def test_a_card_accepted_without_its_gap_fails(self):
        self.assertNotIn("Storyteller", self.built)
        found = self.found({"Storyteller": NO_PAUSE})
        self.assertTrue(any("Storyteller is accepted" in p and "its gap" in p for p in found))

    def test_a_gap_is_not_put_off_with_a_line(self):
        line = {"card": "Souk", "n": "1", "asked": "-", "gap": "-", "why": "not built: later", "at": "engine.tsv:0"}
        self.assertIn(
            "engine.tsv:0: Souk is accepted by the engine and its gap is not built",
            self.found({"Souk": NO_PAUSE}, [*self.lines, line]),
        )

    def test_a_place_in_a_gap_is_one_the_card_opens(self):
        line = {"card": "Souk", "n": "1", "asked": "-", "gap": "turn:MayAct", "why": "cannot matter: no question", "at": "engine.tsv:0"}
        said = "engine.tsv:0: Souk: the card's code opens no turn:MayAct"
        turn = self.turn | {"MayAct": ""}
        run = lambda text: d.engine_problems(self.tables, self.together, [*self.lines, line], self.built | {"Souk": text}, turn)  # noqa: E731
        self.assertIn(said, run(NO_PAUSE))
        self.assertNotIn(said, run("p.lose_coins(n);" + NO_PAUSE))

    def test_a_card_accepted_with_a_choice_it_does_not_ask_fails(self):
        self.assertNotIn("Masquerade", self.built)
        self.assertTrue(any("Masquerade is accepted" in p for p in self.found({"Masquerade": NO_PAUSE})))

    def test_a_card_accepted_without_its_effect_at_a_shared_moment_fails(self):
        self.assertNotIn("Riverboat", self.built)
        said = "Riverboat is accepted by the engine and does nothing at start-of-turn, where together.tsv lists it"
        self.assertEqual(self.found({"Riverboat": NO_PAUSE}), {said})
        self.assertEqual(self.found({"Riverboat": "at_next_turn(me);" + NO_PAUSE}), set())

    def test_a_pause_no_row_speaks_of_fails(self):
        more = self.built["Chapel"].replace("Frame {", "Frame {\n    ask Again(Again),", 1)
        self.assertEqual(self.found({"Chapel": more}), {"Chapel: the code asks Again and no row accounts for it"})

    def test_a_row_without_a_place_needs_a_reason(self):
        lines = [r | ({"asked": "-", "why": ""} if r["card"] == "Chapel" else {}) for r in self.lines]
        self.assertTrue(any("Chapel 1: `why` holds no reason" in p for p in self.found(lines=lines)))

    def test_every_row_has_a_class(self):
        rows = [r for t in self.tables.values() for r in t if r["kind"] != "none"]
        self.assertEqual([r["at"] for r in rows if d.class_of(r) == "?"], [])


if __name__ == "__main__":
    unittest.main()
