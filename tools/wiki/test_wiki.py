#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Tests for the wiki page-list generator and the export checker. No network."""

from __future__ import annotations

import contextlib
import io
import re
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check_export  # noqa: E402
import make_page_lists  # noqa: E402

FIXTURE = HERE / "testdata" / "export-sample.xml"
LISTS = HERE / "testdata" / "lists"


def run_check(*argv: str) -> tuple[int, str]:
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = check_export.main([*argv])
    return code, out.getvalue()


class CheckExportTest(unittest.TestCase):
    def test_counts_pages_and_reports_missing_titles_per_list(self):
        code, text = run_check(str(FIXTURE), "--lists", str(LISTS))
        self.assertEqual(code, 0)
        self.assertIn("4 pages", text)
        self.assertIn("[dominion] requested 3, found 2, missing 1", text)
        self.assertIn("  missing: Moat", text)
        self.assertIn("[rules] requested 4, found 3, missing 1", text)
        self.assertIn("  missing: Supply", text)
        self.assertIn("[all] requested 6, found 4, missing 2", text)

    def test_first_letter_case_and_underscores_are_normalized(self):
        self.assertEqual(check_export.normalize("smithy_shop"), "Smithy shop")
        report = check_export.compare(["smithy"], check_export.read_export(FIXTURE), "x")
        self.assertEqual(report.missing, [])

    def test_redirect_pages_are_reported(self):
        _, text = run_check(str(FIXTURE), "--lists", str(LISTS))
        self.assertIn("  redirect: Turn", text)

    def test_strict_exits_non_zero_when_titles_are_missing(self):
        code, _ = run_check(str(FIXTURE), "--lists", str(LISTS), "--strict")
        self.assertEqual(code, 1)

    def test_unreadable_export_exits_with_two(self):
        with tempfile.TemporaryDirectory() as tmp:
            broken = Path(tmp) / "broken.xml"
            broken.write_text("<mediawiki><page>", encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                code, _ = run_check(str(broken), "--lists", str(LISTS))
        self.assertEqual(code, 2)

    def test_no_page_text_is_printed(self):
        _, text = run_check(str(FIXTURE), "--lists", str(LISTS))
        self.assertNotIn("placeholder text", text)


class MakePageListsTest(unittest.TestCase):
    def test_lists_come_from_card_ids_and_rules(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cards = root / "cards"
            (cards / "nocturne").mkdir(parents=True)
            (cards / "dominion").mkdir()
            (cards / "dominion" / "smithy.toml").write_text('id = "Smithy"\n', encoding="utf-8")
            (cards / "nocturne" / "envious-deluded.toml").write_text('id = "Envious / Deluded"\n', encoding="utf-8")
            rules = root / "rules.txt"
            rules.write_text("# note\n\nTurn\nSmithy\nTurn\n", encoding="utf-8")
            out = root / "out"
            counts = make_page_lists.make_lists(cards, rules, out)
            self.assertEqual(counts, {"dominion": 1, "nocturne": 3, "rules": 2, "all": 5})
            self.assertEqual((out / "dominion.txt").read_text(encoding="utf-8"), "Smithy\n")
            self.assertEqual((out / "nocturne.txt").read_text(encoding="utf-8"), "Envious / Deluded\nEnvious\nDeluded\n")
            self.assertEqual((out / "rules.txt").read_text(encoding="utf-8"), "Turn\nSmithy\n")
            self.assertEqual((out / "all.txt").read_text(encoding="utf-8").splitlines(), ["Smithy", "Envious / Deluded", "Envious", "Deluded", "Turn"])

    def test_alternate_upstream_name_adds_a_title_per_half(self):
        self.assertEqual(make_page_lists.card_titles("Harem"), ["Harem", "Farm"])
        self.assertEqual(make_page_lists.card_titles("Smithy"), ["Smithy"])

    def test_every_name_variant_in_summary_is_covered(self):
        summary = (HERE.parents[1] / "data" / "cards" / "SUMMARY.md").read_text(encoding="utf-8")
        variants = dict(re.findall(r"^- `([^`]+)`: `([^`]+)`$", summary.split("## English name check")[1], re.M))
        self.assertEqual({k: v for k, v in variants.items() if " / " in v}, make_page_lists.ALTERNATE_NAMES)

    def test_real_rules_file_has_titles_and_no_comments(self):
        titles = make_page_lists.read_titles(HERE / "rules-pages.txt")
        self.assertGreater(len(titles), 50)
        self.assertFalse(any(t.startswith("#") for t in titles))
        self.assertEqual(len(titles), len(set(titles)))


if __name__ == "__main__":
    unittest.main()
