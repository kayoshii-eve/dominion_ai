#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Tests for the importer and the validator. They use a small synthetic source and no network."""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import import_dominiontabs as imp  # noqa: E402
import validate  # noqa: E402

SHA = "a" * 40

SETS = {
    "base": {"edition": ["1", "2", "latest"], "no_randomizer": True},
    "dominion1stEdition": {"edition": ["1"]},
    "dominion1stEditionRemoved": {"edition": ["1", "removed"]},
    "dominion2ndEdition": {"edition": ["2", "latest"]},
    "cornucopiaAndGuilds2ndEdition": {"edition": ["2", "latest"]},
    "cornucopia1stEdition": {"edition": ["1"]},
    "guilds1stEdition": {"edition": ["1"]},
    "guilds1stEditionRemoved": {"edition": ["1", "removed"]},
    "guilds-bigbox2-de": {"edition": ["1", "latest"]},
    "empires": {"edition": ["1", "latest"]},
    "animals": {"edition": ["1", "latest"], "fan": True},
    "nocturne": {"edition": ["1", "latest"]},
    "darkAges": {"edition": ["1", "latest"]},
    "plunder": {"edition": ["1", "latest"]},
}


def entry(tag, tags, types, cost=None, **extra):
    result = {"card_tag": tag, "cardset_tags": tags, "types": types}
    if cost is not None:
        result["cost"] = cost
    result.update(extra)
    return result


CARDS = [
    entry("Copper", ["base", "dominion1stEdition", "dominion2ndEdition"], ["Treasure"], "0", randomizer=False, count="60"),
    entry("Start Deck", ["base", "dominion2ndEdition"], ["Start Deck"], ""),
    entry("Smithy", ["dominion1stEdition", "dominion2ndEdition"], ["Action"], "4"),
    entry("Woodcutter", ["dominion1stEdition", "dominion1stEditionRemoved"], ["Action"], "3"),
    entry("Herald", ["guilds1stEdition", "cornucopiaAndGuilds2ndEdition", "guilds-bigbox2-de"], ["Action"], "4+"),
    entry("Masterpiece", ["guilds1stEdition", "guilds1stEditionRemoved", "guilds-bigbox2-de"], ["Treasure"], "3+"),
    entry("Soothsayer BB2DE", ["guilds-bigbox2-de"], ["Action", "Attack"], "5"),
    entry("Rabbits", ["animals"], ["Action", "Attack"], "3"),
    entry("Catapult - Rocks", ["empires"], ["Action", "Attack"], "3*", group_tag="Catapult - Rocks", group_top=True, count="0"),
    entry("Catapult", ["empires"], ["Action", "Attack"], "3", group_tag="Catapult - Rocks", randomizer=False, count="5"),
    entry("Rocks", ["empires"], ["Treasure"], "4", group_tag="Catapult - Rocks", randomizer=False, count="5"),
    entry("Annex", ["empires"], ["Event"], "0", debtcost="8", group_tag="empires events", randomizer=False),
    entry("Wall", ["empires"], ["Landmark"], "", group_tag="empires landmarks", randomizer=False),
    entry("Transmute", ["empires"], ["Action"], "", potcost="1"),
    entry("The Sun's Gift", ["nocturne"], ["Boon"], "", group_tag="nocturne boons", randomizer=False),
    entry("The Moon's Gift", ["nocturne"], ["Boon"], "", group_tag="nocturne boons", randomizer=False),
    entry("Necromancer", ["nocturne"], ["Action"], "4", group_tag="Necromancer - Zombies", group_top=True),
    entry("Zombie Spy", ["nocturne"], ["Action", "Zombie"], "3", group_tag="Necromancer - Zombies", randomizer=False, count="1"),
    entry("Knights", ["darkAges"], ["Action", "Attack", "Knight"], "5"),
    entry("Castles", ["empires"], ["Victory", "Castle"], "3*", count="12"),
    entry("Ruins", ["darkAges"], ["Action", "Ruins"], "0", randomizer=False, count="50"),
    entry("Loot", ["plunder"], ["Treasure", "Loot"], "7*", randomizer=False, count="30"),
]
EN_NAMES = {c["card_tag"]: c["card_tag"] for c in CARDS}
EN_NAMES["Abandoned Mine"] = "Abandoned Mine"

SUPPLEMENT = [
    {"id": "Dame Anna", "header": "Knights", "expansion": "dark-ages", "kind": "kingdom", "group": "Knights", "cost": 5, "types": ["Action", "Attack", "Knight"]},
    {"id": "Abandoned Mine", "header": "Ruins", "expansion": "dark-ages", "kind": "special_supply", "group": "Ruins", "cost": 0, "types": ["Action", "Ruins"]},
]


def build():
    return imp.build(imp.Sources(CARDS, SETS, EN_NAMES), SHA, SUPPLEMENT)


class ImporterTest(unittest.TestCase):
    def setUp(self):
        self.built = build()
        self.cards = {c.id: c for c in self.built.cards}
        self.excluded = {e.card_tag: e.reason for e in self.built.excluded}

    def test_current_edition_filter(self):
        self.assertIn("Smithy", self.cards)
        self.assertEqual(self.excluded["Woodcutter"], imp.Reason.REMOVED)
        self.assertEqual(self.excluded["Masterpiece"], imp.Reason.REMOVED)
        self.assertEqual(self.excluded["Soothsayer BB2DE"], imp.Reason.BIGBOX)
        self.assertEqual(self.excluded["Rabbits"], imp.Reason.FAN)

    def test_placeholders_and_headers_are_excluded(self):
        self.assertEqual(self.excluded["Start Deck"], imp.Reason.PLACEHOLDER)
        self.assertEqual(self.excluded["Catapult - Rocks"], imp.Reason.PILE_HEADER)
        self.assertEqual(self.excluded["Knights"], imp.Reason.SUPPLEMENTED_HEADER)

    def test_cornucopia_and_guilds_split_by_tags(self):
        self.assertEqual(self.cards["Herald"].expansion, "guilds")

    def test_basic_cards_take_the_expansion_of_their_set(self):
        self.assertEqual((self.cards["Copper"].kind, self.cards["Copper"].expansion), (imp.Kind.BASIC_SUPPLY, "dominion"))

    def test_split_pile_members_share_one_kingdom_pile(self):
        self.assertEqual(self.cards["Catapult"].kind, imp.Kind.KINGDOM)
        self.assertEqual(self.cards["Rocks"].kingdom_pile, "Catapult - Rocks")
        members = [self.cards["Catapult"], self.cards["Rocks"]]
        self.assertEqual({c.kingdom_pile for c in members}, {"Catapult - Rocks"})

    def test_randomizer_less_cards_are_not_kingdom_cards(self):
        self.assertEqual(self.cards["Zombie Spy"].kind, imp.Kind.NON_SUPPLY)
        self.assertEqual(self.cards["Necromancer"].kingdom_pile, "Necromancer")

    def test_cost_parsing(self):
        self.assertEqual(self.cards["Herald"].cost, imp.Cost(4, suffix="+"))
        self.assertEqual(self.cards["Annex"].cost, imp.Cost(0, debt=8))
        self.assertEqual(self.cards["Transmute"].cost, imp.Cost(0, potion=True))
        self.assertIsNone(self.cards["Wall"].cost)

    def test_landscape_and_component_groups_are_dropped(self):
        self.assertTrue(self.cards["Annex"].pile.is_empty())
        self.assertTrue(self.cards["The Sun's Gift"].pile.is_empty())
        self.assertEqual(self.cards["Zombie Spy"].pile.group, "Necromancer - Zombies")

    def test_supplement_cards_are_marked_assumed(self):
        anna = self.cards["Dame Anna"]
        self.assertTrue(anna.assumed)
        self.assertEqual(anna.kingdom_pile, "Knights")
        self.assertEqual(self.cards["Abandoned Mine"].kind, imp.Kind.SPECIAL_SUPPLY)
        self.assertTrue(self.cards["Abandoned Mine"].en_us_name_found)
        self.assertFalse(anna.en_us_name_found)

    def test_supplement_shadowing_a_source_card_is_refused(self):
        shadow = [{**SUPPLEMENT[0], "id": "Smithy"}]
        with self.assertRaises(SystemExit):
            imp.build(imp.Sources(CARDS, SETS, EN_NAMES), SHA, shadow)

    def test_a_type_fix_replaces_the_source_types_until_the_source_has_them(self):
        with mock.patch.dict(imp.TYPE_FIXES, {"Smithy": ("Action", "Attack")}):
            self.assertEqual({c.id: c.types for c in build().cards}["Smithy"], ("Action", "Attack"))
        with mock.patch.dict(imp.TYPE_FIXES, {"Smithy": ("Action",)}):
            with self.assertRaises(SystemExit):
                build()

    def test_unknown_current_edition_set_stops_the_import(self):
        sets = {**SETS, "arcana": {"edition": ["1", "latest"]}}
        cards = CARDS + [entry("Study", ["arcana"], ["Action"], "5")]
        with self.assertRaises(SystemExit):
            imp.build(imp.Sources(cards, sets, {**EN_NAMES, "Study": "Study"}), SHA, SUPPLEMENT)

    def test_rendered_cards_are_valid_toml_with_no_card_text(self):
        files = imp.render_tree(self.built)
        for rel, text in files.items():
            if rel.endswith(".toml"):
                data = tomllib.loads(text)
                self.assertNotIn("description", data)
                self.assertNotIn("extra", data)
        self.assertEqual(tomllib.loads(files["dominion/copper.toml"])["pile"], {"randomizer": False, "count": 60})

    def test_an_expansion_can_be_dropped(self):
        built = imp.build(imp.Sources(CARDS, SETS, EN_NAMES), SHA, SUPPLEMENT, frozenset({"empires"}))
        self.assertFalse(any(c.expansion == "empires" for c in built.cards))
        self.assertIn(imp.Reason.DROPPED, {e.reason for e in built.excluded})
        self.assertIn("Smithy", {c.id for c in built.cards})

    def test_rendering_twice_is_identical(self):
        self.assertEqual(imp.render_tree(self.built), imp.render_tree(build()))

    def test_write_then_check_roundtrip_and_stale_detection(self):
        files = imp.render_tree(self.built)
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "README.md").write_text("kept", encoding="utf-8")
            imp.write_tree(root, files)
            self.assertEqual(imp.diff_tree(root, files), [])
            (root / "dominion" / "smithy.toml").write_text("id = 'x'\n", encoding="utf-8")
            (root / "dominion" / "extra.toml").write_text("id = 'y'\n", encoding="utf-8")
            problems = imp.diff_tree(root, files)
            self.assertIn("differs: dominion/smithy.toml", problems)
            self.assertIn("stale file: dominion/extra.toml", problems)
            imp.write_tree(root, files)
            self.assertEqual(imp.diff_tree(root, files), [])
            self.assertEqual((root / "README.md").read_text(encoding="utf-8"), "kept")


class ValidatorTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        imp.write_tree(self.root, imp.render_tree(build()))
        card_ids = sorted(tomllib.loads(path.read_text(encoding="utf-8"))["id"] for path in self.root.glob("*/*.toml"))
        (self.root / validate.IDS_FILE).write_text(validate.render_ids(card_ids), encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def edit(self, rel, old, new):
        path = self.root / rel
        text = path.read_text(encoding="utf-8")
        self.assertIn(old, text)
        path.write_text(text.replace(old, new, 1), encoding="utf-8")

    def problems(self):
        return validate.validate(self.root)

    def test_generated_tree_is_valid(self):
        self.assertEqual(self.problems(), [])

    def test_unknown_kind(self):
        self.edit("dominion/smithy.toml", 'kind = "kingdom"', 'kind = "bogus"')
        self.assertTrue(any("kind must be one of" in p for p in self.problems()))

    def test_unknown_type(self):
        self.edit("dominion/smithy.toml", 'types = ["Action"]', 'types = ["Action", "Spell"]')
        self.assertTrue(any("unknown type 'Spell'" in p for p in self.problems()))

    def test_card_text_fields_are_rejected(self):
        for key in ("description", "extra"):
            with self.subTest(key=key):
                path = self.root / "dominion" / "smithy.toml"
                original = path.read_text(encoding="utf-8")
                path.write_text(f'{key} = "Draw cards."\n' + original, encoding="utf-8")
                self.assertTrue(any(f"field '{key}' would hold card text" in p for p in self.problems()))
                path.write_text(original, encoding="utf-8")

    def test_long_prose_is_rejected(self):
        self.edit("dominion/smithy.toml", 'id = "Smithy"', 'id = "Smithy"\nname_ja = "' + "あ" * 130 + '"\nname_ja_source = "x"')
        self.assertTrue(any("may not hold prose" in p for p in self.problems()))

    def test_slug_and_directory_must_match(self):
        (self.root / "dominion" / "smithy.toml").rename(self.root / "dominion" / "smithy-2.toml")
        self.assertTrue(any("does not match slug" in p for p in self.problems()))
        self.edit("dominion/smithy-2.toml", 'expansion = "dominion"', 'expansion = "intrigue"')
        self.assertTrue(any("does not match directory" in p for p in self.problems()))

    def test_duplicate_ids(self):
        text = (self.root / "dominion" / "smithy.toml").read_text(encoding="utf-8")
        (self.root / "dark-ages" / "smithy.toml").write_text(text.replace('expansion = "dominion"', 'expansion = "dark-ages"'), encoding="utf-8")
        self.assertTrue(any("is also used by" in p for p in self.problems()))

    def test_kingdom_pile_and_cost_rules(self):
        self.edit("dominion/smithy.toml", 'kingdom_pile = "Smithy"\n', "")
        self.assertTrue(any("kingdom_pile must be present" in p for p in self.problems()))

    def test_assumed_only_for_supplement(self):
        self.edit("dark-ages/dame-anna.toml", "assumed = true\n", "")
        self.assertTrue(any("assumed = true must be set" in p for p in self.problems()))

    def test_stray_file_in_card_root(self):
        (self.root / "notes.txt").write_text("x", encoding="utf-8")
        self.assertTrue(any("unexpected file" in p for p in self.problems()))

    def ids_lines(self):
        return (self.root / validate.IDS_FILE).read_text(encoding="utf-8").splitlines()

    def write_ids(self, lines):
        (self.root / validate.IDS_FILE).write_text("\n".join(lines) + "\n", encoding="utf-8")

    def test_missing_index_is_rejected(self):
        (self.root / validate.IDS_FILE).unlink()
        self.assertTrue(any("ids.txt: missing" in p for p in self.problems()))

    def test_new_card_needs_a_number_and_appending_keeps_the_index_valid(self):
        text = (self.root / "dominion" / "smithy.toml").read_text(encoding="utf-8")
        (self.root / "dominion" / "forge.toml").write_text(text.replace('"Smithy"', '"Forge"'), encoding="utf-8")
        self.assertTrue(any("'Forge' has no number" in p for p in self.problems()))
        lines = self.ids_lines()
        count = sum(1 for line in lines if line and not line.startswith("#"))
        self.write_ids(lines + [f"{count}\tForge"])
        self.assertEqual(self.problems(), [])

    def test_renumbering_is_rejected(self):
        lines = self.ids_lines()
        first = next(i for i, line in enumerate(lines) if line.startswith("0\t"))
        a, b = lines[first].split("\t")[1], lines[first + 1].split("\t")[1]
        lines[first], lines[first + 1] = f"0\t{b}", f"1\t{a}"
        self.write_ids(lines)
        self.assertTrue(any("append-only" in p for p in self.problems()))

    def test_insertion_in_the_middle_is_rejected_even_when_refrozen_numbers_are_kept_contiguous(self):
        lines = self.ids_lines()
        first = next(i for i, line in enumerate(lines) if line.startswith("0\t"))
        body = [line.split("\t")[1] for line in lines[first:]]
        body.insert(1, "Forge")
        text = (self.root / "dominion" / "smithy.toml").read_text(encoding="utf-8")
        (self.root / "dominion" / "forge.toml").write_text(text.replace('"Smithy"', '"Forge"'), encoding="utf-8")
        self.write_ids(lines[:first] + [f"{n}\t{card_id}" for n, card_id in enumerate(body)])
        self.assertTrue(any("first" in p and "changed" in p for p in self.problems()))

    def test_removed_card_must_be_retired_not_deleted(self):
        (self.root / "dominion" / "smithy.toml").unlink()
        self.assertTrue(any("'Smithy' has no card file" in p for p in self.problems()))
        lines = [line + "\tretired" if line.endswith("\tSmithy") else line for line in self.ids_lines()]
        self.write_ids(lines)
        self.assertTrue(any("first" in p and "changed" in p for p in self.problems()))
        (self.root / validate.IDS_FILE).write_text(validate.freeze("\n".join(lines) + "\n"), encoding="utf-8")
        self.assertEqual(self.problems(), [])

    def test_a_deleted_line_reports_one_numbering_problem(self):
        lines = self.ids_lines()
        first = next(i for i, line in enumerate(lines) if line.startswith("0\t"))
        del lines[first + 1]
        self.write_ids(lines)
        self.assertEqual(sum("numbers count up from 0" in p for p in self.problems()), 1)

    def test_a_case_change_says_to_fix_the_spelling(self):
        lines = [line.replace("\tSmithy", "\tsmithy") for line in self.ids_lines()]
        (self.root / validate.IDS_FILE).write_text(validate.freeze("\n".join(lines) + "\n"), encoding="utf-8")
        problems = self.problems()
        self.assertTrue(any("fix the spelling" in p for p in problems))
        self.assertFalse(any("has no number" in p for p in problems))

    def test_reorder_then_refreeze_is_caught_by_the_base_file(self):
        base = self.root.parent / f"{self.root.name}-ids-base.txt"
        base.write_text((self.root / validate.IDS_FILE).read_text(encoding="utf-8"), encoding="utf-8")
        try:
            lines = self.ids_lines()
            first = next(i for i, line in enumerate(lines) if line.startswith("0\t"))
            a, b = lines[first].split("\t")[1], lines[first + 1].split("\t")[1]
            lines[first], lines[first + 1] = f"0\t{b}", f"1\t{a}"
            self.write_ids(lines)
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                validate.main(["--root", str(self.root), "--freeze"])
            self.assertEqual(self.problems(), [], "the re-pinned file passes on its own")
            self.assertTrue(any("in the base file" in p for p in validate.validate(self.root, base)))
        finally:
            base.unlink()

    def test_appending_and_retiring_keep_the_base_prefix(self):
        base = self.root.parent / f"{self.root.name}-ids-base.txt"
        base.write_text((self.root / validate.IDS_FILE).read_text(encoding="utf-8"), encoding="utf-8")
        try:
            lines = [line + "\tretired" if line.endswith("\tSmithy") else line for line in self.ids_lines()]
            count = sum(1 for line in lines if line and not line.startswith("#"))
            self.write_ids(lines + [f"{count}\tForge"])
            self.assertEqual(validate.check_base(self.root / validate.IDS_FILE, base), [])
        finally:
            base.unlink()

    def test_main_exit_codes(self):
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(validate.main(["--root", str(self.root)]), 0)
            self.edit("dominion/smithy.toml", 'kind = "kingdom"', 'kind = "bogus"')
            self.assertEqual(validate.main(["--root", str(self.root)]), 1)


if __name__ == "__main__":
    unittest.main()
