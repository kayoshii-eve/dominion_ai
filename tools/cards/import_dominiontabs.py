#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Generate data/cards/ from sumpfork/dominiontabs card_db_src at a pinned commit.

Reads names, costs, types, set membership and grouping only. The `description` and
`extra` fields of the language files are never read into the output.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import sys
import tomllib
import urllib.request
from collections import Counter, defaultdict
from dataclasses import dataclass, field, replace
from enum import StrEnum
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
PINNED_SHA = "b10025b1ce4a1deabe674977c82724eecabaff07"
RAW_URL = "https://raw.githubusercontent.com/sumpfork/dominiontabs/{sha}/card_db_src/{path}"
API_MASTER_URL = "https://api.github.com/repos/sumpfork/dominiontabs/commits/master"
SOURCE_FILES = ("cards_db.json", "sets_db.json", "types_db.json", "en_us/cards_en_us.json")

LANDSCAPE_TYPES = frozenset({"Event", "Landmark", "Project", "Way", "Ally", "Trait", "Prophecy"})
COMPONENT_TYPES = frozenset({"Boon", "Hex", "State", "Artifact"})
PLACEHOLDER_TYPES = frozenset({"Start Deck", "Trash"})
RUINS_TYPE = "Ruins"
BASIC_SET_TAG = "base"
BIGBOX_TAGS = frozenset({"guilds-bigbox2-de", "promo-bigbox2-de"})
NOT_A_SET_TAGS = frozenset({"extras"})

EXPANSION_BY_TAG = {
    "dominion2ndEdition": "dominion",
    "intrigue2ndEdition": "intrigue",
    "seaside2ndEdition": "seaside",
    "alchemy": "alchemy",
    "prosperity2ndEdition": "prosperity",
    "hinterlands2ndEdition": "hinterlands",
    "darkAges": "dark-ages",
    "adventures": "adventures",
    "empires": "empires",
    "nocturne": "nocturne",
    "renaissance": "renaissance",
    "menagerie": "menagerie",
    "allies": "allies",
    "plunder": "plunder",
    "risingSun": "rising-sun",
    "promo": "promo",
}
CORNUCOPIA_GUILDS_TAG = "cornucopiaAndGuilds2ndEdition"
EXPANSION_ORDER = (
    "dominion", "intrigue", "seaside", "alchemy", "prosperity", "cornucopia", "hinterlands",
    "dark-ages", "guilds", "adventures", "empires", "nocturne", "renaissance", "menagerie",
    "allies", "plunder", "rising-sun", "promo",
)

SUPPLEMENT_HEADERS = frozenset({"Knights", "Castles", "Ruins", "Loot"})
SUPPLEMENT_PATH = Path(__file__).with_name("supplement.toml")

# Types that dominiontabs lists wrong, read from the card images in the Allies rulebook.
TYPE_FIXES: dict[str, tuple[str, ...]] = {
    "Barbarian": ("Action", "Attack"),
    "Student": ("Action", "Wizard", "Liaison"),
}

# Kingdom pile counts from the Wikipedia table (docs/research/data-and-formats.md 1.1),
# second-edition value where two are given. None means the table has no row.
WIKI_KINGDOM_PILES: dict[str, int | None] = {
    "dominion": None, "intrigue": 26, "seaside": 27, "alchemy": 12, "prosperity": 25,
    "cornucopia": 13, "hinterlands": 26, "dark-ages": 35, "guilds": 13, "adventures": 30,
    "empires": 24, "nocturne": 33, "renaissance": 25, "menagerie": 30, "allies": 31,
    "plunder": 40, "rising-sun": 25, "promo": None,
}
MISMATCH_NOTES: dict[str, str] = {}


class Kind(StrEnum):
    KINGDOM = "kingdom"
    BASIC_SUPPLY = "basic_supply"
    SPECIAL_SUPPLY = "special_supply"
    NON_SUPPLY = "non_supply"
    LANDSCAPE = "landscape"
    COMPONENT = "component"


class Reason(StrEnum):
    REMOVED = "removed-or-replaced"
    FAN = "fan-set"
    BIGBOX = "bigbox-duplicate"
    NOT_A_SET = "not-a-published-set"
    PLACEHOLDER = "placeholder"
    PILE_HEADER = "pile-header"
    SUPPLEMENTED_HEADER = "pile-header-supplemented"
    DROPPED = "expansion-dropped"


@dataclass(frozen=True)
class Cost:
    coins: int
    potion: bool = False
    debt: int = 0
    suffix: str = ""


@dataclass(frozen=True)
class Pile:
    group: str | None = None
    group_top: bool = False
    randomizer: bool | None = None
    count: int | None = None

    def is_empty(self) -> bool:
        return self.group is None and self.randomizer is None and self.count is None


@dataclass(frozen=True)
class Card:
    id: str
    expansion: str
    kind: Kind
    types: tuple[str, ...]
    cost: Cost | None
    pile: Pile
    kingdom_pile: str | None
    card_tag: str
    cardset_tags: tuple[str, ...]
    origin: str
    header: str | None = None
    assumed: bool = False
    en_us_name_found: bool | None = None


@dataclass(frozen=True)
class Excluded:
    card_tag: str
    cardset_tags: tuple[str, ...]
    reason: Reason
    detail: str


@dataclass
class Built:
    sha: str
    cards: list[Card] = field(default_factory=list)
    excluded: list[Excluded] = field(default_factory=list)
    name_variants: list[tuple[str, str]] = field(default_factory=list)


@dataclass(frozen=True)
class Sources:
    cards: list[dict]
    sets: dict[str, dict]
    en_names: dict[str, str]


def slugify(card_id: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", card_id.lower()).strip("-")


def source_dir(sha: str) -> Path:
    return REPO_ROOT / "sources" / "dominiontabs" / sha


def fetch(url: str) -> bytes:
    request = urllib.request.Request(url, headers={"User-Agent": "dominion-card-importer"})
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


def resolve_master_sha() -> str:
    return json.loads(fetch(API_MASTER_URL))["sha"]


def download_sources(sha: str) -> Path:
    target = source_dir(sha)
    for rel in SOURCE_FILES:
        path = target / rel
        if path.exists():
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        data = fetch(RAW_URL.format(sha=sha, path=rel))
        json.loads(data)
        partial = path.with_suffix(path.suffix + ".part")
        partial.write_bytes(data)
        partial.rename(path)
        print(f"downloaded {rel}", file=sys.stderr)
    return target


def load_sources(directory: Path) -> Sources:
    cards = json.loads((directory / "cards_db.json").read_text(encoding="utf-8"))
    sets = json.loads((directory / "sets_db.json").read_text(encoding="utf-8"))
    en_raw = json.loads((directory / "en_us" / "cards_en_us.json").read_text(encoding="utf-8"))
    return Sources(cards, sets, {tag: entry["name"] for tag, entry in en_raw.items()})


def load_supplement(path: Path = SUPPLEMENT_PATH) -> list[dict]:
    return tomllib.loads(path.read_text(encoding="utf-8"))["card"]


def primary_tags(entry: dict, sets: dict[str, dict]) -> list[str]:
    """Set tags that make an entry part of the current edition."""
    result = []
    for tag in entry["cardset_tags"]:
        info = sets.get(tag)
        if info is None or "latest" not in info.get("edition", []):
            continue
        if info.get("fan") or tag in BIGBOX_TAGS or tag in NOT_A_SET_TAGS:
            continue
        result.append(tag)
    return result


def exclusion_for_edition(entry: dict, sets: dict[str, dict]) -> Excluded | None:
    if primary_tags(entry, sets):
        return None
    tags = entry["cardset_tags"]
    if any(sets.get(t, {}).get("fan") for t in tags):
        reason, detail = Reason.FAN, "fan set"
    elif all(t in BIGBOX_TAGS for t in tags):
        reason, detail = Reason.BIGBOX, "German big box variant with no current-edition set"
    elif any(t in NOT_A_SET_TAGS for t in tags):
        reason, detail = Reason.NOT_A_SET, "extras set"
    else:
        reason, detail = Reason.REMOVED, "no set tag marked latest"
    return Excluded(entry["card_tag"], tuple(tags), reason, detail)


def expansion_of(entry: dict, primary: list[str]) -> str:
    tags = entry["cardset_tags"]
    found = set()
    for tag in primary:
        if tag == BASIC_SET_TAG:
            continue
        if tag == CORNUCOPIA_GUILDS_TAG:
            if any(t.startswith("guilds") for t in tags):
                found.add("guilds")
            elif any(t.startswith("cornucopia") for t in tags):
                found.add("cornucopia")
            else:
                raise SystemExit(f"{entry['card_tag']}: cannot split Cornucopia and Guilds from {tags}")
        elif tag in EXPANSION_BY_TAG:
            found.add(EXPANSION_BY_TAG[tag])
        else:
            raise SystemExit(
                f"{entry['card_tag']}: unknown current-edition set tag {tag!r}; "
                "add it to EXPANSION_BY_TAG after deciding whether it is in scope"
            )
    if len(found) != 1:
        raise SystemExit(f"{entry['card_tag']}: expected exactly one expansion, got {sorted(found)}")
    return found.pop()


def parse_cost(entry: dict) -> Cost | None:
    raw = entry.get("cost")
    if raw is None:
        return None
    suffix = ""
    if raw and raw[-1] in "+*":
        raw, suffix = raw[:-1], entry["cost"][-1]
    potion = bool(entry.get("potcost"))
    debt = int(entry.get("debtcost") or 0)
    if raw == "":
        if not potion and not debt:
            return None
        raw = "0"
    return Cost(coins=int(raw), potion=potion, debt=debt, suffix=suffix)


def is_header_sheet(entry: dict) -> bool:
    return bool(entry.get("group_top")) and str(entry.get("count")) == "0" and bool(entry.get("group_tag"))


def build_pile(entry: dict) -> Pile:
    count = entry.get("count")
    return Pile(
        group=entry.get("group_tag"),
        group_top=bool(entry.get("group_top")) and bool(entry.get("group_tag")),
        randomizer=entry.get("randomizer"),
        count=int(count) if count is not None else None,
    )


def classify(types: frozenset[str], is_basic: bool, in_header_group: bool, pile: Pile) -> Kind:
    if types & LANDSCAPE_TYPES:
        return Kind.LANDSCAPE
    if types & COMPONENT_TYPES:
        return Kind.COMPONENT
    if is_basic:
        return Kind.BASIC_SUPPLY
    if in_header_group:
        return Kind.KINGDOM
    if pile.randomizer is False:
        return Kind.SPECIAL_SUPPLY if RUINS_TYPE in types else Kind.NON_SUPPLY
    return Kind.KINGDOM


def drop_category_groups(cards: list[Card]) -> list[Card]:
    """Landscape and component groups only name a category such as 'nocturne boons'."""
    members: dict[str, list[Card]] = defaultdict(list)
    for card in cards:
        if card.pile.group:
            members[card.pile.group].append(card)
    category = {
        group
        for group, cs in members.items()
        if all(c.kind in (Kind.LANDSCAPE, Kind.COMPONENT) for c in cs)
    }
    result = []
    for card in cards:
        if card.pile.group in category or card.kind is Kind.LANDSCAPE:
            card = replace(card, pile=Pile())
        result.append(card)
    return result


def build(sources: Sources, sha: str, supplement: list[dict], dropped: frozenset[str] = frozenset()) -> Built:
    built = Built(sha=sha)
    sets = sources.sets
    header_groups = {
        e["group_tag"] for e in sources.cards if is_header_sheet(e) and primary_tags(e, sets)
    } | {"Knights", "Castles"}
    present_tags = {e["card_tag"] for e in sources.cards}

    for header in SUPPLEMENT_HEADERS:
        if header not in present_tags:
            raise SystemExit(f"supplement header {header!r} is missing from the source")
    for item in supplement:
        if item["id"] in present_tags:
            raise SystemExit(f"{item['id']!r} is now in dominiontabs; remove it from supplement.toml")

    cards: list[Card] = []
    for entry in sources.cards:
        tag = entry["card_tag"]
        tags = tuple(entry["cardset_tags"])
        types = tuple(entry["types"])
        if tag in TYPE_FIXES:
            if types == TYPE_FIXES[tag]:
                raise SystemExit(f"dominiontabs now has the types of {tag!r}; remove it from TYPE_FIXES")
            types = TYPE_FIXES[tag]
        type_set = frozenset(types)
        if type_set & PLACEHOLDER_TYPES:
            built.excluded.append(Excluded(tag, tags, Reason.PLACEHOLDER, "not a card"))
            continue
        edition_exclusion = exclusion_for_edition(entry, sets)
        if edition_exclusion:
            built.excluded.append(edition_exclusion)
            continue
        if tag in SUPPLEMENT_HEADERS:
            built.excluded.append(
                Excluded(tag, tags, Reason.SUPPLEMENTED_HEADER, "sheet for a pile whose cards the source lacks; see supplement.toml")
            )
            continue
        if is_header_sheet(entry):
            built.excluded.append(
                Excluded(tag, tags, Reason.PILE_HEADER, f"sheet for the kingdom pile {entry['group_tag']!r}; its cards are listed individually")
            )
            continue
        primary = primary_tags(entry, sets)
        pile = build_pile(entry)
        in_header_group = pile.group in header_groups
        kind = classify(type_set, BASIC_SET_TAG in primary, in_header_group, pile)
        kingdom_pile = None
        if kind is Kind.KINGDOM:
            kingdom_pile = pile.group if in_header_group else tag
        cost = parse_cost(entry)
        if cost is None and kind not in (Kind.LANDSCAPE, Kind.COMPONENT):
            raise SystemExit(f"{tag}: kind {kind} needs a cost but the source has none")
        cards.append(
            Card(
                id=tag, expansion=expansion_of(entry, primary), kind=kind, types=types,
                cost=cost, pile=pile, kingdom_pile=kingdom_pile, card_tag=tag,
                cardset_tags=tags, origin="dominiontabs",
            )
        )

    for item in supplement:
        group = item["group"]
        kind = Kind(item["kind"])
        cards.append(
            Card(
                id=item["id"], expansion=item["expansion"], kind=kind,
                types=tuple(item["types"]), cost=Cost(coins=item["cost"]),
                pile=Pile(group=group), kingdom_pile=group if kind is Kind.KINGDOM else None,
                card_tag=item["header"], cardset_tags=(), origin="supplement",
                header=item["header"], assumed=True,
                en_us_name_found=item["id"] in sources.en_names,
            )
        )

    cards = drop_category_groups(cards)
    for card in cards:
        if card.expansion in dropped:
            built.excluded.append(
                Excluded(card.card_tag, card.cardset_tags, Reason.DROPPED, f"{card.id}: expansion {card.expansion} dropped by --drop-expansion")
            )
    cards = [c for c in cards if c.expansion not in dropped]
    order = {e: i for i, e in enumerate(EXPANSION_ORDER)}
    cards.sort(key=lambda c: (order[c.expansion], slugify(c.id)))
    ids = Counter(c.id for c in cards)
    duplicates = sorted(i for i, n in ids.items() if n > 1)
    if duplicates:
        raise SystemExit(f"duplicate card ids: {duplicates}")
    slugs = Counter((c.expansion, slugify(c.id)) for c in cards)
    clashes = sorted(k for k, n in slugs.items() if n > 1)
    if clashes:
        raise SystemExit(f"slug collisions: {clashes}")
    built.cards = cards
    built.name_variants = sorted(
        (c.id, sources.en_names[c.id])
        for c in cards
        if c.origin == "dominiontabs" and c.id in sources.en_names and sources.en_names[c.id] != c.id
    )
    missing = sorted(c.id for c in cards if c.origin == "dominiontabs" and c.id not in sources.en_names)
    if missing:
        raise SystemExit(f"cards without an English name entry: {missing}")
    return built


def toml_str(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


def toml_array(values) -> str:
    return "[" + ", ".join(toml_str(v) for v in values) + "]"


def render_card(card: Card, sha: str) -> str:
    lines = [
        f"id = {toml_str(card.id)}",
        f"expansion = {toml_str(card.expansion)}",
        f"kind = {toml_str(card.kind)}",
    ]
    if card.kingdom_pile is not None:
        lines.append(f"kingdom_pile = {toml_str(card.kingdom_pile)}")
    lines.append(f"types = {toml_array(card.types)}")
    if card.assumed:
        lines.append("assumed = true")
    if card.cost is not None:
        lines += ["", "[cost]", f"coins = {card.cost.coins}"]
        if card.cost.potion:
            lines.append("potion = true")
        if card.cost.debt:
            lines.append(f"debt = {card.cost.debt}")
        if card.cost.suffix:
            lines.append(f"suffix = {toml_str(card.cost.suffix)}")
    if not card.pile.is_empty():
        lines += ["", "[pile]"]
        if card.pile.group is not None:
            lines.append(f"group = {toml_str(card.pile.group)}")
        if card.pile.group_top:
            lines.append("group_top = true")
        if card.pile.randomizer is not None:
            lines.append(f"randomizer = {str(card.pile.randomizer).lower()}")
        if card.pile.count is not None:
            lines.append(f"count = {card.pile.count}")
    lines += ["", "[source]", f"origin = {toml_str(card.origin)}", f"sha = {toml_str(sha)}"]
    lines.append(f"card_tag = {toml_str(card.card_tag)}")
    if card.origin == "dominiontabs":
        lines.append(f"cardset_tags = {toml_array(card.cardset_tags)}")
    else:
        lines.append(f"header = {toml_str(card.header)}")
        lines.append(f"en_us_name_found = {str(card.en_us_name_found).lower()}")
    return "\n".join(lines) + "\n"


def kingdom_pile_counts(cards: list[Card]) -> dict[str, int]:
    piles: dict[str, set[str]] = defaultdict(set)
    for card in cards:
        if card.kingdom_pile is not None:
            piles[card.expansion].add(card.kingdom_pile)
    return {exp: len(piles[exp]) for exp in EXPANSION_ORDER}


def render_summary(built: Built) -> str:
    kinds = list(Kind)
    by_exp_kind = Counter((c.expansion, c.kind) for c in built.cards)
    piles = kingdom_pile_counts(built.cards)
    out = [
        "# Card database summary",
        "",
        "Generated by `tools/cards/import_dominiontabs.py`. Do not edit by hand.",
        "",
        f"dominiontabs commit: `{built.sha}`",
        "",
        "## Cards per expansion and kind",
        "",
        "| expansion | " + " | ".join(kinds) + " | total |",
        "|---|" + "---|" * (len(kinds) + 1),
    ]
    for exp in EXPANSION_ORDER:
        counts = [by_exp_kind[(exp, k)] for k in kinds]
        out.append(f"| {exp} | " + " | ".join(map(str, counts)) + f" | {sum(counts)} |")
    totals = [sum(by_exp_kind[(e, k)] for e in EXPANSION_ORDER) for k in kinds]
    out.append("| **total** | " + " | ".join(map(str, totals)) + f" | {sum(totals)} |")
    out += [
        "",
        "## Kingdom piles against the Wikipedia table",
        "",
        "Wikipedia values come from `docs/research/data-and-formats.md` section 1.1 "
        "(second-edition value where two are given). A split pile, Knights, or Castles counts as one pile.",
        "",
        "| expansion | kingdom piles | Wikipedia | result | note |",
        "|---|---|---|---|---|",
    ]
    for exp in EXPANSION_ORDER:
        ours, wiki = piles[exp], WIKI_KINGDOM_PILES[exp]
        if wiki is None:
            out.append(f"| {exp} | {ours} | no row | n/a | not in the Wikipedia table |")
        elif ours == wiki:
            out.append(f"| {exp} | {ours} | {wiki} | match | |")
        else:
            note = MISMATCH_NOTES.get(exp, "unexplained")
            out.append(f"| {exp} | {ours} | {wiki} | MISMATCH | {note} |")
    assumed = [c for c in built.cards if c.assumed]
    out += [
        "",
        "## Cards not in dominiontabs",
        "",
        f"{len(assumed)} cards come from `tools/cards/supplement.toml` and carry `assumed = true`. "
        "dominiontabs holds one sheet entry for each of their piles, not the cards. "
        "Verify them against the wiki export.",
        "",
    ]
    for header in sorted({c.header for c in assumed}):
        names = ", ".join(c.id for c in assumed if c.header == header)
        out.append(f"- {header}: {names}")
    out += ["", "## English name check", ""]
    if built.name_variants:
        out.append("The id is the dominiontabs `card_tag`. These cards have a different `name` in `cards_en_us.json`:")
        out.append("")
        out += [f"- `{tag}`: `{name}`" for tag, name in built.name_variants]
    else:
        out.append("Every id equals its English `name`.")
    not_found = [c.id for c in assumed if not c.en_us_name_found]
    out += ["", f"Supplement names absent from `cards_en_us.json`: {', '.join(not_found) or 'none'}."]
    return "\n".join(out) + "\n"


def render_excluded(built: Built) -> str:
    out = [
        "# Excluded dominiontabs entries",
        "",
        "Generated by `tools/cards/import_dominiontabs.py`. Do not edit by hand.",
        "",
        f"dominiontabs commit: `{built.sha}`. {len(built.excluded)} entries are not in the database.",
        "",
    ]
    by_reason: dict[Reason, list[Excluded]] = defaultdict(list)
    for item in built.excluded:
        by_reason[item.reason].append(item)
    for reason in Reason:
        items = by_reason.get(reason)
        if not items:
            continue
        out += [f"## {reason} ({len(items)})", "", "| card_tag | cardset_tags | detail |", "|---|---|---|"]
        for item in items:
            tags = ", ".join(item.cardset_tags)
            out.append(f"| {item.card_tag} | {tags} | {item.detail} |")
        out.append("")
    return "\n".join(out)


def render_tree(built: Built) -> dict[str, str]:
    files = {f"{c.expansion}/{slugify(c.id)}.toml": render_card(c, built.sha) for c in built.cards}
    files["SUMMARY.md"] = render_summary(built)
    files["EXCLUDED.md"] = render_excluded(built)
    return files


def existing_generated(root: Path) -> set[str]:
    found = {p.relative_to(root).as_posix() for p in root.glob("*/*.toml")} if root.exists() else set()
    for name in ("SUMMARY.md", "EXCLUDED.md"):
        if (root / name).exists():
            found.add(name)
    return found


def write_tree(root: Path, files: dict[str, str]) -> None:
    for stale in existing_generated(root) - files.keys():
        (root / stale).unlink()
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    for directory in sorted(root.glob("*/")):
        if directory.is_dir() and not any(directory.iterdir()):
            shutil.rmtree(directory)


def diff_tree(root: Path, files: dict[str, str]) -> list[str]:
    problems = []
    current = existing_generated(root)
    problems += [f"stale file: {p}" for p in sorted(current - files.keys())]
    problems += [f"missing file: {p}" for p in sorted(files.keys() - current)]
    for rel in sorted(files.keys() & current):
        if (root / rel).read_text(encoding="utf-8") != files[rel]:
            problems.append(f"differs: {rel}")
    return problems


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", default=PINNED_SHA, help="dominiontabs commit to use (default: pinned)")
    parser.add_argument("--check", action="store_true", help="fail when data/cards differs from the generated tree")
    parser.add_argument("--print-master-sha", action="store_true", help="print the current master commit and exit")
    parser.add_argument("--drop-expansion", action="append", default=[], metavar="ID", help="leave an expansion out (for example promo); repeat to drop several")
    parser.add_argument("--out", type=Path, default=REPO_ROOT / "data" / "cards", help="output directory")
    args = parser.parse_args(argv)
    if args.print_master_sha:
        print(resolve_master_sha())
        return 0
    if not re.fullmatch(r"[0-9a-f]{40}", args.sha):
        parser.error("--sha must be a full 40-character commit hash")
    sources = load_sources(download_sources(args.sha))
    unknown = sorted(set(args.drop_expansion) - set(EXPANSION_ORDER))
    if unknown:
        parser.error(f"unknown expansion ids: {unknown}")
    built = build(sources, args.sha, load_supplement(), frozenset(args.drop_expansion))
    files = render_tree(built)
    if args.check:
        problems = diff_tree(args.out, files)
        for line in problems:
            print(line)
        print(f"{'FAIL' if problems else 'ok'}: {len(built.cards)} cards, {len(problems)} differences")
        return 1 if problems else 0
    write_tree(args.out, files)
    print(f"wrote {len(built.cards)} cards, excluded {len(built.excluded)} entries, to {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
