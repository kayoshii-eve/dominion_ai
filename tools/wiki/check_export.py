#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Count the pages in MediaWiki XML export files and list the requested titles that are missing.

Usage: check_export.py EXPORT.xml [EXPORT.xml ...] [--lists sources/wiki-pages] [--strict]
Prints the page count per file, then for each list file (*.txt) the requested, found, and
missing titles. A page that is a redirect counts as found and is reported separately.
The page text is never read into the report.
"""

from __future__ import annotations

import argparse
import sys
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]


@dataclass(frozen=True)
class ExportedPage:
    title: str
    redirect_to: str | None


def normalize(title: str) -> str:
    """MediaWiki treats underscores as spaces and ignores the case of the first letter."""
    collapsed = " ".join(title.replace("_", " ").split())
    return collapsed[:1].upper() + collapsed[1:]


def local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def read_export(path: Path) -> list[ExportedPage]:
    pages = []
    for _, element in ET.iterparse(path, events=("end",)):
        if local(element.tag) != "page":
            continue
        title = next((c.text or "" for c in element if local(c.tag) == "title"), "")
        redirect = next((c.get("title") for c in element if local(c.tag) == "redirect"), None)
        pages.append(ExportedPage(title.strip(), redirect))
        element.clear()
    return pages


def read_list(path: Path) -> list[str]:
    lines = (line.strip() for line in path.read_text(encoding="utf-8").splitlines())
    return [line for line in lines if line and not line.startswith("#")]


@dataclass(frozen=True)
class ListReport:
    name: str
    requested: int
    found: int
    missing: list[str]
    redirected: list[str]


def compare(requested: list[str], exported: list[ExportedPage], name: str) -> ListReport:
    have = {normalize(p.title): p for p in exported}
    found = [t for t in requested if normalize(t) in have]
    missing = [t for t in requested if normalize(t) not in have]
    redirected = [t for t in found if have[normalize(t)].redirect_to is not None]
    return ListReport(name, len(requested), len(found), missing, redirected)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exports", nargs="+", type=Path, help="MediaWiki XML export files")
    parser.add_argument("--lists", type=Path, default=REPO_ROOT / "sources" / "wiki-pages")
    parser.add_argument("--strict", action="store_true", help="exit 1 when any requested title is missing")
    args = parser.parse_args(argv)

    exported: list[ExportedPage] = []
    for path in args.exports:
        try:
            pages = read_export(path)
        except (ET.ParseError, OSError) as error:
            print(f"{path}: cannot read export: {error}", file=sys.stderr)
            return 2
        print(f"{path}: {len(pages)} pages")
        exported += pages
    print(f"total: {len(exported)} pages, {len({normalize(p.title) for p in exported})} distinct titles")

    any_missing = False
    list_files = sorted(args.lists.glob("*.txt")) if args.lists.is_dir() else []
    if not list_files:
        print(f"no list files in {args.lists}")
    for list_file in list_files:
        report = compare(read_list(list_file), exported, list_file.stem)
        any_missing |= bool(report.missing)
        print(f"\n[{report.name}] requested {report.requested}, found {report.found}, missing {len(report.missing)}")
        for title in report.missing:
            print(f"  missing: {title}")
        for title in report.redirected:
            print(f"  redirect: {title}")
    return 1 if args.strict and any_missing else 0


if __name__ == "__main__":
    sys.exit(main())
