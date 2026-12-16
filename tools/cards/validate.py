#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Check every card file under data/cards against the schema in data/cards/README.md.

Prints one line per problem and exits non-zero when there is any. The constants below are
restated on purpose and not imported from the importer, so that the validator catches
mistakes in the importer.
"""

from __future__ import annotations

import argparse
import hashlib
import re
import sys
import tomllib
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]

EXPANSIONS = {
    "dominion", "intrigue", "seaside", "alchemy", "prosperity", "cornucopia", "hinterlands",
    "dark-ages", "guilds", "adventures", "empires", "nocturne", "renaissance", "menagerie",
    "allies", "plunder", "rising-sun", "promo",
}
KINDS = {"kingdom", "basic_supply", "special_supply", "non_supply", "landscape", "component"}
KINDS_WITH_COST = {"kingdom", "basic_supply", "special_supply", "non_supply"}
LANDSCAPE_TYPES = {"Event", "Landmark", "Project", "Way", "Ally", "Trait", "Prophecy"}
COMPONENT_TYPES = {"Boon", "Hex", "State", "Artifact"}
KNOWN_TYPES = {
    "Action", "Ally", "Artifact", "Attack", "Augur", "Boon", "Castle", "Clash", "Command", "Curse",
    "Doom", "Duration", "Event", "Fate", "Fort", "Gathering", "Heirloom", "Hex", "Knight",
    "Landmark", "Liaison", "Loot", "Looter", "Night", "Odyssey", "Omen", "Prize", "Project",
    "Prophecy", "Reaction", "Reserve", "Reward", "Ruins", "Shadow", "Shelter", "Spirit", "State",
    "Townsfolk", "Trait", "Traveller", "Treasure", "Victory", "Way", "Wizard", "Zombie",
}
TOP_LEVEL_KEYS = {
    "id", "expansion", "kind", "kingdom_pile", "types", "assumed", "name_ja", "name_ja_source",
    "cost", "pile", "source",
}
RESERVED_KEYS = {"effect", "rulings"}
FORBIDDEN_KEYS = {"description", "extra"}
COST_KEYS = {"coins", "potion", "debt", "suffix"}
PILE_KEYS = {"group", "group_top", "randomizer", "count"}
SOURCE_KEYS = {"origin", "sha", "card_tag", "cardset_tags", "header", "en_us_name_found"}
ORIGINS = {"dominiontabs", "supplement"}
IDS_FILE = "ids.txt"
ROOT_FILES = {"SUMMARY.md", "EXCLUDED.md", "README.md", IDS_FILE}
EXPANSION_ORDER = [
    "dominion", "intrigue", "seaside", "alchemy", "prosperity", "cornucopia", "hinterlands",
    "dark-ages", "guilds", "adventures", "empires", "nocturne", "renaissance", "menagerie",
    "allies", "plunder", "rising-sun", "promo",
]
MAX_PROSE = 120


def slugify(card_id: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", card_id.lower()).strip("-")


def long_strings(value, path: str):
    if isinstance(value, str):
        if len(value) > MAX_PROSE:
            yield f"{path} holds {len(value)} characters; fields may not hold prose over {MAX_PROSE}"
    elif isinstance(value, dict):
        for key, item in value.items():
            yield from long_strings(item, f"{path}.{key}")
    elif isinstance(value, list):
        for index, item in enumerate(value):
            yield from long_strings(item, f"{path}[{index}]")


def is_int(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def check_cost(cost) -> list[str]:
    if not isinstance(cost, dict):
        return ["cost must be a table"]
    problems = [f"cost has unknown key {k!r}" for k in cost.keys() - COST_KEYS]
    if not is_int(cost.get("coins")) or cost["coins"] < 0:
        problems.append("cost.coins must be an integer >= 0")
    if "potion" in cost and cost["potion"] is not True:
        problems.append("cost.potion must be true when present")
    if "debt" in cost and (not is_int(cost["debt"]) or cost["debt"] < 1):
        problems.append("cost.debt must be an integer >= 1 when present")
    if "suffix" in cost and cost["suffix"] not in ("+", "*"):
        problems.append("cost.suffix must be '+' or '*'")
    return problems


def check_pile(pile) -> list[str]:
    if not isinstance(pile, dict):
        return ["pile must be a table"]
    problems = [f"pile has unknown key {k!r}" for k in pile.keys() - PILE_KEYS]
    if "group" in pile and not (isinstance(pile["group"], str) and pile["group"]):
        problems.append("pile.group must be a non-empty string")
    if "group_top" in pile and pile["group_top"] is not True:
        problems.append("pile.group_top must be true when present")
    if "randomizer" in pile and not isinstance(pile["randomizer"], bool):
        problems.append("pile.randomizer must be a boolean")
    if "count" in pile and (not is_int(pile["count"]) or pile["count"] < 0):
        problems.append("pile.count must be an integer >= 0")
    return problems


def check_source(source, assumed) -> list[str]:
    if not isinstance(source, dict):
        return ["source must be a table"]
    problems = [f"source has unknown key {k!r}" for k in source.keys() - SOURCE_KEYS]
    if source.get("origin") not in ORIGINS:
        problems.append(f"source.origin must be one of {sorted(ORIGINS)}")
    if not re.fullmatch(r"[0-9a-f]{40}", str(source.get("sha", ""))):
        problems.append("source.sha must be a 40-character commit hash")
    if not (isinstance(source.get("card_tag"), str) and source["card_tag"]):
        problems.append("source.card_tag must be a non-empty string")
    if source.get("origin") == "dominiontabs" and not source.get("cardset_tags"):
        problems.append("source.cardset_tags must list the dominiontabs set tags")
    if (source.get("origin") == "supplement") != (assumed is True):
        problems.append("assumed = true must be set exactly for origin = supplement")
    return problems


def check_card(data: dict, expansion_dir: str, stem: str) -> list[str]:
    problems = []
    for key in data.keys():
        if key in FORBIDDEN_KEYS:
            problems.append(f"field {key!r} would hold card text")
        elif key not in TOP_LEVEL_KEYS and key not in RESERVED_KEYS:
            problems.append(f"unknown field {key!r}")
    card_id = data.get("id")
    if not (isinstance(card_id, str) and card_id):
        return problems + ["id must be a non-empty string"]
    if slugify(card_id) != stem:
        problems.append(f"file name {stem!r} does not match slug {slugify(card_id)!r} of id")
    if data.get("expansion") != expansion_dir:
        problems.append(f"expansion {data.get('expansion')!r} does not match directory {expansion_dir!r}")
    if expansion_dir not in EXPANSIONS:
        problems.append(f"directory {expansion_dir!r} is not a known expansion")
    kind = data.get("kind")
    if kind not in KINDS:
        problems.append(f"kind must be one of {sorted(KINDS)}")
    types = data.get("types")
    if not (isinstance(types, list) and types and all(isinstance(t, str) for t in types)):
        problems.append("types must be a non-empty array of strings")
        types = []
    problems += [f"unknown type {t!r}" for t in types if t not in KNOWN_TYPES]
    type_set = set(types)
    if kind == "landscape" and not type_set & LANDSCAPE_TYPES:
        problems.append("kind landscape needs a landscape type")
    if kind == "component" and not type_set & COMPONENT_TYPES:
        problems.append("kind component needs a component type")
    if kind in KINDS_WITH_COST and type_set & (LANDSCAPE_TYPES | COMPONENT_TYPES):
        problems.append(f"kind {kind} cannot hold a landscape or component type")
    if (kind == "kingdom") != ("kingdom_pile" in data):
        problems.append("kingdom_pile must be present exactly when kind is kingdom")
    if "cost" in data:
        problems += check_cost(data["cost"])
    elif kind in KINDS_WITH_COST:
        problems.append(f"kind {kind} needs a cost table")
    if "pile" in data:
        problems += check_pile(data["pile"])
    problems += check_source(data.get("source"), data.get("assumed"))
    if "assumed" in data and data["assumed"] is not True:
        problems.append("assumed must be true when present")
    if ("name_ja" in data) != ("name_ja_source" in data):
        problems.append("name_ja and name_ja_source must appear together")
    for key, value in data.items():
        if key not in RESERVED_KEYS:
            problems += list(long_strings(value, key))
    return problems


def validate(root: Path, base: Path | None = None) -> list[str]:
    problems: list[str] = []
    if not root.is_dir():
        return [f"{root}: not a directory"]
    ids: dict[str, str] = {}
    shas: set[str] = set()
    count = 0
    for entry in sorted(root.iterdir()):
        rel = entry.name
        if entry.is_file():
            if rel not in ROOT_FILES:
                problems.append(f"{rel}: unexpected file in the card root")
            continue
        for path in sorted(entry.iterdir()):
            label = f"{rel}/{path.name}"
            if path.suffix != ".toml" or not path.is_file():
                problems.append(f"{label}: only .toml card files belong here")
                continue
            count += 1
            try:
                data = tomllib.loads(path.read_text(encoding="utf-8"))
            except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
                problems.append(f"{label}: invalid TOML: {error}")
                continue
            problems += [f"{label}: {p}" for p in check_card(data, entry.name, path.stem)]
            card_id = data.get("id")
            if isinstance(card_id, str):
                if card_id in ids:
                    problems.append(f"{label}: id {card_id!r} is also used by {ids[card_id]}")
                ids.setdefault(card_id, label)
            sha = (data.get("source") or {}).get("sha")
            if isinstance(sha, str):
                shas.add(sha)
    if count == 0:
        problems.append(f"{root}: no card files found")
    if len(shas) > 1:
        problems.append(f"{root}: cards cite more than one dominiontabs commit: {sorted(shas)}")
    if count:
        problems += check_ids(root / IDS_FILE, set(ids))
    if base is not None:
        problems += check_base(root / IDS_FILE, base)
    return problems


def ids_digest(lines: list[str]) -> str:
    return hashlib.sha256("\n".join(lines).encode("utf-8")).hexdigest()


def render_ids(card_ids: list[str]) -> str:
    """A fresh index numbering `card_ids` in the given order, frozen over every line."""
    lines = [f"{n}\t{card_id}" for n, card_id in enumerate(card_ids)]
    return freeze(IDS_HEADER + "\n".join(lines) + "\n")


IDS_HEADER = (
    "# Stable card numbers: the engine's CardId and the policy's action index.\n"
    "# Append only. A new card gets the next number at the end. Never renumber or delete a line;\n"
    "# mark a card that left data/cards with a third column: retired.\n"
    "# The frozen line pins the first N lines; tools/cards/validate.py --freeze moves it to the end.\n"
)


def freeze(text: str) -> str:
    kept = [line for line in text.splitlines() if not line.startswith("# frozen ")]
    data = [line for line in kept if line and not line.startswith("#")]
    head = [line for line in kept if line.startswith("#")]
    body = [line for line in kept if line and not line.startswith("#")]
    return "\n".join(head + [f"# frozen {len(data)} {ids_digest(data)}"] + body) + "\n"


def check_ids(path: Path, card_ids: set[str]) -> list[str]:
    label = IDS_FILE
    if not path.is_file():
        return [f"{label}: missing; every card needs a stable number (docs/adr/0010)"]
    problems: list[str] = []
    frozen: list[tuple[int, str]] = []
    data: list[str] = []
    active: dict[str, int] = {}
    seen: set[str] = set()
    misnumbered = False
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("# frozen "):
            parts = line.split()
            if len(parts) != 4 or not parts[2].isdigit():
                problems.append(f"{label}: malformed frozen line {line!r}")
            else:
                frozen.append((int(parts[2]), parts[3]))
            continue
        if not line or line.startswith("#"):
            continue
        fields = line.split("\t")
        number = len(data)
        data.append(line)
        if len(fields) not in (2, 3) or (len(fields) == 3 and fields[2] != "retired"):
            problems.append(f"{label}: line for number {number} must be '<number>\\t<id>' or end in '\\tretired'")
            continue
        if fields[0] != str(number) and not misnumbered:
            misnumbered = True
            problems.append(
                f"{label}: line {number + 1} of the numbered lines says {fields[0]!r} but must say {number}; "
                "numbers count up from 0 without gaps. Restore the deleted or moved line; "
                "later lines are not checked until this one is fixed"
            )
        card_id = fields[1]
        if card_id in seen:
            problems.append(f"{label}: {card_id!r} has two numbers")
        seen.add(card_id)
        if len(fields) == 3:
            if card_id in card_ids:
                problems.append(f"{label}: {card_id!r} is retired but still has a card file")
        else:
            active[card_id] = number
    if len(frozen) != 1:
        problems.append(f"{label}: needs exactly one '# frozen <count> <sha256>' line")
    else:
        count, digest = frozen[0]
        if count > len(data) or ids_digest(data[:count]) != digest:
            problems.append(
                f"{label}: the first {count} numbered lines changed; numbers are append-only, "
                "so a new card goes at the end and a removed card is marked retired"
            )
    by_folded = {card_id.casefold(): card_id for card_id in seen}
    for card_id in sorted(card_ids - active.keys() - (seen - active.keys())):
        listed = by_folded.get(card_id.casefold())
        if listed is not None:
            problems.append(
                f"{label}: lists {listed!r} where the card file says {card_id!r}; fix the spelling in {label} "
                "and keep its number"
            )
        else:
            problems.append(f"{label}: {card_id!r} has no number; append '<next number>\\t{card_id}' at the end")
    folded_cards = {card_id.casefold() for card_id in card_ids}
    for card_id in sorted(active.keys() - card_ids):
        if card_id.casefold() not in folded_cards:
            problems.append(f"{label}: {card_id!r} has no card file; mark it retired instead of deleting the line")
    return problems


def numbered(text: str) -> list[tuple[str, str]]:
    """(number, id) of each numbered line, ignoring a trailing retired column."""
    out = []
    for line in text.splitlines():
        if line and not line.startswith("#"):
            fields = line.split("\t")
            out.append((fields[0], fields[1] if len(fields) > 1 else ""))
    return out


def check_base(path: Path, base: Path) -> list[str]:
    """Every numbered line of the base file (origin/main's) must still be there, in place.

    The frozen line lives in the file it protects, so `--freeze` can re-pin a renumbering; the
    base file is the copy no branch can edit (docs/adr/0010).
    """
    if not path.is_file():
        return []
    ours = numbered(path.read_text(encoding="utf-8"))
    for i, line in enumerate(numbered(base.read_text(encoding="utf-8"))):
        if i >= len(ours) or ours[i] != line:
            found = ours[i] if i < len(ours) else "nothing"
            return [
                f"{IDS_FILE}: number {line[0]} is {line[1]!r} in the base file {base} but {found!r} here; "
                "numbers are append-only, so restore that line and add new cards at the end"
            ]
    return []


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=REPO_ROOT / "data" / "cards")
    parser.add_argument("--freeze", action="store_true", help=f"move the frozen line of {IDS_FILE} to cover every line")
    parser.add_argument("--base", type=Path, help=f"an older {IDS_FILE} whose numbered lines must be a prefix of this one")
    args = parser.parse_args(argv)
    if args.freeze:
        path = args.root / IDS_FILE
        path.write_text(freeze(path.read_text(encoding="utf-8")), encoding="utf-8")
    problems = validate(args.root, args.base)
    for line in problems:
        print(line)
    if problems:
        print(f"FAIL: {len(problems)} problems", file=sys.stderr)
        return 1
    print(f"ok: {sum(1 for _ in args.root.glob('*/*.toml'))} card files valid")
    return 0


if __name__ == "__main__":
    sys.exit(main())
