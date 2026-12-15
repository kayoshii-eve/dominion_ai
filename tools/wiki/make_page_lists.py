#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Write the wiki page lists for Special:Export from data/cards and tools/wiki/rules-pages.txt.

Output, one page title per line:
  <out>/<expansion-id>.txt   the card ids of that expansion
  <out>/rules.txt            rules-pages.txt without comment and blank lines
  <out>/all.txt              every title above, de-duplicated
A card id that holds " / " (a two-sided state card) also yields one title per side.
A card listed in ALTERNATE_NAMES also yields one title per half of its upstream name.
"""

from __future__ import annotations

import argparse
import sys
import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]


# The importer keeps the upstream English name only in SUMMARY.md, not in the card files.
# Where that name differs from the id and holds " / ", the wiki has a page for each half,
# so the export must request both. Add a card here when SUMMARY.md "English name check" lists one.
ALTERNATE_NAMES = {"Harem": "Harem / Farm"}


def read_titles(path: Path) -> list[str]:
    titles = []
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            titles.append(line)
    return unique(titles)


def unique(titles: list[str]) -> list[str]:
    return list(dict.fromkeys(titles))


def card_titles(card_id: str) -> list[str]:
    parts = [p.strip() for p in card_id.split(" / ")]
    titles = [card_id, *parts] if len(parts) > 1 else [card_id]
    alternate = ALTERNATE_NAMES.get(card_id)
    if alternate and alternate != card_id and " / " in alternate:
        titles += [p.strip() for p in alternate.split(" / ")]
    return unique(titles)


def expansion_titles(cards_root: Path) -> dict[str, list[str]]:
    result: dict[str, list[str]] = {}
    for directory in sorted(p for p in cards_root.iterdir() if p.is_dir()):
        titles: list[str] = []
        for path in sorted(directory.glob("*.toml")):
            titles += card_titles(tomllib.loads(path.read_text(encoding="utf-8"))["id"])
        result[directory.name] = unique(titles)
    return result


def write_list(path: Path, titles: list[str]) -> None:
    path.write_text("\n".join(titles) + "\n", encoding="utf-8")


def make_lists(cards_root: Path, rules_file: Path, out: Path) -> dict[str, int]:
    out.mkdir(parents=True, exist_ok=True)
    lists = expansion_titles(cards_root)
    lists["rules"] = read_titles(rules_file)
    lists["all"] = unique([t for titles in lists.values() for t in titles])
    for name, titles in lists.items():
        write_list(out / f"{name}.txt", titles)
    return {name: len(titles) for name, titles in lists.items()}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cards", type=Path, default=REPO_ROOT / "data" / "cards")
    parser.add_argument("--rules", type=Path, default=Path(__file__).with_name("rules-pages.txt"))
    parser.add_argument("--out", type=Path, default=REPO_ROOT / "sources" / "wiki-pages")
    args = parser.parse_args(argv)
    counts = make_lists(args.cards, args.rules, args.out)
    for name, count in counts.items():
        print(f"{count:5d}  {args.out / (name + '.txt')}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
