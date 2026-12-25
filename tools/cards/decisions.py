#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""The catalogue of decisions against data/cards and against the engine (docs/design/decisions.md).

`data/decisions/<expansion>.tsv` lists every point at which a player has a choice, made from the
cards and not from the engine. `data/decisions/engine.tsv` says for each row of a card the engine
accepts where the engine asks it:

    card   as in data/cards/ids.txt
    n      the row of the card
    asked  comma-separated: `step:Name` (a pause of the card's `frames!`), `Other Card:Name` (a pause
           of another card's file), `window:When` (a window of turn.rs), `turn:Name` (a decision of
           the turn structure), `always` (an answer that stands beside every decision, as paying off
           Debt), or `-` when it is not asked
    gap    for a row with a `gap`: `step:Name` or `turn:Name` that opens the place for it, else `-`;
           `turn:MayAct` only when the card's own code opens it
    why    needed for each `-`: `not built: ...`, `cannot matter: ...`, or `recorded: Q-0000 ...`
           for a reading of docs/rules/open-questions.md; beside a place it says what that place leaves out

What several effects do at one moment, and in which order, is a decision of the rules and not of one
card: the rows `turn-order` stand in `rules.tsv`, and `data/decisions/together.tsv` lists for each moment
the cards that bring an effect to it (`moment card turn matters source doubt`). In engine.tsv the
`n` of such a line is the moment, written only when the engine's card has no effect in that window.
A line with the `n` `forced` names a pause of the code that is no choice, with the reason.

The check fails when a card of ids.txt has no row, when a card file is added to the engine whose rows
or whose gaps have no line in engine.tsv, when a line names a pause the code does not have, and when
the code has a pause or a window's effect no row accounts for.

    uv run tools/cards/decisions.py                # the check
    uv run tools/cards/decisions.py --asks         # every decision the engine's code asks, by asker and step
    uv run tools/cards/decisions.py --differences  # the rows the engine does not ask, with the reasons
    uv run tools/cards/decisions.py --classes      # the rows of each class of docs/design/decisions.md
    uv run tools/cards/decisions.py --draft        # lines for the rows engine.tsv lacks, to be read and corrected
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from collections import Counter
from collections.abc import Callable
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
COLUMNS = "card n who turn when kind among min max order limit matters gap source doubt".split()
ENGINE_COLUMNS = "card n asked gap why".split()
WHO = {"player", "other", "each"}
TURN = {"own", "others", "any"}
KINDS = {
    "may", "one", "set", "order", "mode", "pile", "name", "number", "amount", "buy", "play", "react",
    "turn-order", "where", "none",
}
REASONS = re.compile(r"(not built|cannot matter): .|recorded: Q-\d{4} .")
# How a card's code opens `turn:MayAct`, the place between two instructions.
MAY_ACT = re.compile(r"\bmay_act\(|\blose_coins\(")
TOGETHER_COLUMNS = "moment card turn matters source doubt".split()
# The moments at which effects of several cards can be due, and the windows of turn.rs that list them.
MOMENTS = {
    "start-of-turn": "StartOfTurn TurnBegins", "attack-reaction": "AttackPlayed", "before-play": "Played", "after-play": "ActionResolved",
    "start-of-buy": "BuyPhaseStart", "gain": "Gain", "trash": "Trash", "discard": "Discard", "shuffle": "Shuffle",
    "cleanup": "CleanupStart LeavesPlay", "end-of-turn": "TurnEnd", "buy": "", "end-of-buy": "BuyPhaseEnd", "reveal": "", "between-turns": "",
}
# Moments whose name is the `when` of a row; at the others a row's `when` says something else too.
WHEN_IS_MOMENT = {"start-of-turn", "attack-reaction", "start-of-buy", "end-of-buy", "gain", "trash", "discard", "shuffle", "end-of-turn", "between-turns"}
# The classes of docs/design/decisions.md, by what an answer points at and what the choice needs to
# see. A row belongs to the first class whose test it passes; `r` is a row, `a` its `among`.
HAND = re.compile(r"hand|Coppers in|Treasures in hand|this card and")
SEEN = re.compile(r"looked-at|revealed|3 cards|top card")
SET = ("set", "number", "amount")
CLASSES: list[tuple[str, Callable[[dict[str, str], str], bool]]] = [
    ("set-up", lambda r, a: r["when"] == "set-up"),
    ("order-due", lambda r, a: r["kind"] == "turn-order"),
    ("possessor", lambda r, a: r["card"] == "Possessed turn"),
    ("way", lambda r, a: "this Way" in a or a == "replacing effects"),
    ("tokens", lambda r, a: r["card"] in ("Coffers", "Villagers")),
    ("debt", lambda r, a: r["card"] == "Debt"),
    ("shuffle", lambda r, a: r["when"] == "shuffle"),
    ("boon-hex", lambda r, a: "Boon" in a or r["when"].startswith("other:boon") or r["when"].startswith("other:hex")),
    ("attack-reaction", lambda r, a: r["when"] == "attack-reaction"),
    ("reaction", lambda r, a: r["kind"] == "react"),
    ("name", lambda r, a: r["kind"] == "name"),
    ("where-deck", lambda r, a: r["kind"] == "where" and ("deck" in a or "position" in a)),
    ("discard-top", lambda r, a: r["kind"] == "where" or r["kind"] == "order" and discards(r)),
    ("order-play", lambda r, a: r["kind"] == "order" and ("set aside" in a or "set-aside" in a or "supply" in a or a == "modes")),
    ("order-deck", lambda r, a: r["kind"] == "order"),
    ("tavern", lambda r, a: r["when"] == "call" or "avern" in a),
    ("from-play", lambda r, a: "play" in a and r["kind"] in ("may", "one", "set") and "hand" not in a and not a.startswith("play the")),
    ("gained-card", lambda r, a: r["when"] == "gain" and r["kind"] in ("may", "where") or a == "exile"),
    ("turn-play", lambda r, a: a == "phase or next play" or r["kind"] in ("play", "may") and ("Treasure" in r["card"] or "phase" in r["when"] or "now, later" in a or "in the Action phase" in a or "play next" in a or "play order" in a)),
    ("buy-landscape", lambda r, a: r["kind"] == "buy" and a == "landscapes"),
    ("buy-pile", lambda r, a: r["kind"] == "buy" and a == "piles"),
    ("play-hand", lambda r, a: r["kind"] == "play" and "hand" in a),
    ("play-elsewhere", lambda r, a: r["kind"] in ("play", "buy") or a.startswith("play ")),
    ("own-pick-of-theirs", lambda r, a: "hand of other" in a or SEEN.search(a) is not None and "other player" in r["limit"]),
    ("gain-pile", lambda r, a: r["kind"] in ("pile", "one") and "supply" in a),
    ("cleanup", lambda r, a: r["when"] == "cleanup"),
    ("pile-mark", lambda r, a: a in ("piles", "Spirit piles") or r["kind"] == "pile"),
    ("trash-exile", lambda r, a: "trash" in a and r["kind"] == "one" or "Exile" in a and r["kind"] != "may"),
    ("discard-pile", lambda r, a: "discard" in a and r["kind"] in ("one", "set", "may") and "hand" not in a and "3 cards" not in a),
    ("looked-at", lambda r, a: SEEN.search(a) is not None and r["kind"] in ("one", "set", "may", "mode") and "3 cards" not in a),
    ("their-hand", lambda r, a: r["who"] == "other" and r["kind"] in ("one", "set", "may") and HAND.search(a) is not None),
    ("hand-one", lambda r, a: r["kind"] == "one" and r["min"] != "0"),
    ("hand-one-may", lambda r, a: r["kind"] in ("one", "may") and HAND.search(a) is not None),
    ("hand-number", lambda r, a: r["kind"] == "set" and r["min"] == r["max"]),
    ("hand-set", lambda r, a: r["kind"] == "set"),
    ("amount", lambda r, a: r["kind"] in SET),
    ("mode", lambda r, a: r["kind"] in ("mode", "may", "one")),
]


def discards(r: dict[str, str]) -> bool:
    """An order in which cards go to the discard pile."""
    return "discard" in r["among"] + r["limit"] and "onto the deck" not in r["among"] and "back" not in r["limit"] and "top of the deck" not in r["limit"]


# Rows of `rules.tsv` are not cards; engine.tsv holds a line for each of them too.
RULES = "rules"


class Pause(NamedTuple):
    step: int
    how: str  # "ask" or "pick"
    name: str
    answer: str


class Problem(Exception):
    pass


def read_tsv(path: Path, columns: list[str]) -> list[dict[str, str]]:
    lines = path.read_text().split("\n")
    if lines[-1] != "" or lines[0].split("\t") != columns:
        raise Problem(f"{path.name}: the header is not {' '.join(columns)}, or the last line has no end")
    out = []
    for i, line in enumerate(lines[1:-1], 2):
        cells = line.split("\t")
        if len(cells) != len(columns):
            raise Problem(f"{path.name}:{i}: {len(cells)} columns, not {len(columns)}")
        out.append(dict(zip(columns, cells)) | {"at": f"{path.name}:{i}"})
    return out


def cards(root: Path) -> dict[str, str]:
    """Card id to `expansion/slug`."""
    return {tomllib.loads(f.read_text())["id"]: f"{f.parent.name}/{f.stem}" for f in sorted((root / "data/cards").glob("*/*.toml"))}


def table_problems(rows: list[dict[str, str]], expansion: str, own: list[str]) -> list[str]:
    """What is wrong with one table; `own` are the cards of its directory, empty for `rules`."""
    out = []
    by_card: dict[str, list[dict[str, str]]] = {}
    for r in rows:
        by_card.setdefault(r["card"], []).append(r)
        kind = r["kind"]
        if kind not in KINDS:
            out.append(f"{r['at']}: unknown kind {kind!r}")
        elif kind == "turn-order" and own:
            out.append(f"{r['at']}: an order among effects due together belongs in together.tsv")
        elif kind != "none":
            if r["who"] not in WHO or r["turn"] not in TURN or not r["when"]:
                out.append(f"{r['at']}: who, turn or when is empty or unknown")
            for bound in ("min", "max"):
                if not re.fullmatch(r"\d+|all|X", r[bound]):
                    out.append(f"{r['at']}: {bound} is {r[bound]!r}")
    for card, of in by_card.items():
        if [r["n"] for r in of] != [str(i) for i in range(1, len(of) + 1)]:
            out.append(f"{expansion}.tsv: the rows of {card} are not numbered 1 to {len(of)} in order")
        if len(of) > 1 and any(r["kind"] == "none" and not r["doubt"] and not r["gap"] and expansion != RULES for r in of):
            out.append(f"{expansion}.tsv: {card} has a row `none` beside others")
    if own:
        out += [f"{expansion}.tsv: no row for {c}" for c in own if c not in by_card]
        out += [f"{expansion}.tsv: {c} is no card of {expansion}" for c in by_card if c not in own]
    return out


def code(path: Path) -> str:
    """A card file or turn.rs without its tests."""
    return path.read_text().split("#[cfg(test)]\nmod tests")[0]


def pauses(text: str) -> list[Pause]:
    """The pauses of a card file that wait for a decision, by their place in its `frames!`: that
    place is the `step` of the decision's kind."""
    out = []
    for block in re.finditer(r"frames!\s*[({]\s*\w+\s*=>\s*enum\s+\w+\s*\{([^}]*)\}", text):
        for step, (how, name, of) in enumerate(re.findall(r"(\w+)\s+(\w+)\(([^)]*)\)", block[1])):
            if how in ("ask", "pick"):
                body = re.search(rf"\bDecide<\w+>\s+for\s+{re.escape(of)}\b.*?type Answer = ([^;]+);", text, re.S)
                out.append(Pause(step, how, name, body[1] if how == "ask" and body else "a set"))
    return out


def moments(text: str) -> set[str]:
    """The moments at which a card's code puts an effect into a window."""
    whens = set(re.findall(r"\bWhen::(\w+)", text))
    if re.search(r"\bat_next_turn(_for)?\(|\bkeep_group\(", text):
        whens.add("StartOfTurn")
    if re.search(r"\bbefore_next_turn\(", text):
        whens.add("TurnBegins")
    if "HandCleanup" in whens:  # Clean-up has a second window, right before the hand is discarded
        whens.add("CleanupStart")
    return {m for m, w in MOMENTS.items() if whens.intersection(w.split())}


def engine(root: Path) -> tuple[dict[str, str], dict[str, str]]:
    """The code of every accepted card by id, and of the turn structure's decisions by name."""
    slugs = {s.replace("-", "_"): c for c, s in cards(root).items()}
    folder = root / "engine/src/cards"
    built = {slugs[str(f.relative_to(folder).with_suffix(""))]: code(f) for f in sorted(folder.glob("*/*.rs"))}
    turn = code(root / "engine/src/turn.rs")
    asks = {m[1]: m[0] for m in re.finditer(r"impl Decide<Engine> for (\w+) \{.*?\n\}", turn, re.S)}
    if re.search(r"\bstruct MayAct\b", turn):  # answered by the frame itself, with no `Decide`
        asks["MayAct"] = ""
    whens = re.search(r"enum When \{(.*?)\n\}", turn, re.S)
    for name in re.findall(r"^    (\w+),", whens[1] if whens else "", re.M):
        asks[f"window:{name}"] = ""
    return built, asks


def engine_problems(
    tables: dict[str, list[dict[str, str]]],
    together: list[dict[str, str]],
    lines: list[dict[str, str]],
    built: dict[str, str],
    turn: dict[str, str],
) -> list[str]:
    rows = {(r["card"], r["n"]): r for x, t in tables.items() for r in t if x == RULES or r["card"] in built}
    said: dict[tuple[str, str], dict[str, str]] = {}
    out = []
    steps = {c: {p.name for p in pauses(text)} for c, text in built.items()}
    used: set[tuple[str, str]] = set()

    def places(line: dict[str, str], column: str) -> None:
        for at in line[column].split(","):
            before, _, name = at.strip().rpartition(":")
            card = line["card"] if before == "step" else before
            if card in steps:
                known = name in steps[card]
                used.add((card, name))
            elif before == "window":
                known = at.strip() in turn
            elif before == "turn":
                known = name in turn
            else:
                known = at.strip() == "always" and column == "asked"
            if not known:
                out.append(f"{line['at']}: {line['card']} {line['n']}: the engine's code has no {at.strip()}")

    listed = {(r["card"], r["moment"]) for r in together if r["card"] in built}
    acts = {(c, m) for c, text in built.items() for m in moments(text)}
    for card, moment in sorted(acts - listed):
        out.append(f"{card}: the code acts at {moment} and together.tsv does not list it there")
    silent = listed - acts

    for line in lines:
        key = (line["card"], line["n"])
        if key in silent:
            silent.discard(key)
            if line["asked"] != "-" or not REASONS.match(line["why"]):
                out.append(f"{line['at']}: {key[0]} at {key[1]}: `asked` is `-` and `why` says why")
            continue
        if key[1] == "forced" and key[0] in built:
            places(line, "asked")
            if not REASONS.match(line["why"]):
                out.append(f"{line['at']}: {key[0]}: `why` says why {line['asked']} is no choice")
            continue
        if key in said:
            out.append(f"{line['at']}: a second line for {key[0]} {key[1]}")
        said[key] = line
        row = rows.get(key)
        if row is None:
            out.append(f"{line['at']}: {key[0]} {key[1]} is no row of a card the engine accepts, or of rules.tsv")
            continue
        open_ends = [c for c in ("asked", "gap") if line[c] == "-"]
        for column in ("asked", "gap"):
            if line[column] not in ("", "-"):
                places(line, column)
        if not line["asked"]:
            out.append(f"{line['at']}: `asked` is empty")
        if bool(line["gap"]) != bool(row["gap"]):
            out.append(f"{line['at']}: {key[0]} {key[1]}: `gap` must be filled exactly when the row has a gap")
        if (open_ends or line["why"]) and not REASONS.match(line["why"]):
            out.append(f"{line['at']}: {key[0]} {key[1]}: `why` holds no reason")
        opens = "MayAct" in turn and MAY_ACT.search(built.get(key[0], "")) is not None
        if key[0] in built and "turn:MayAct" in line["gap"] and not opens:
            out.append(f"{line['at']}: {key[0]}: the card's code opens no turn:MayAct")
        if line["gap"] == "-" and opens:
            out.append(f"{line['at']}: {key[0]}: the card's code opens turn:MayAct and `gap` does not say so")
        if line["gap"] == "-" and line["why"].startswith("not built") and key[0] in built:
            out.append(f"{line['at']}: {key[0]} is accepted by the engine and its gap is not built")
    for card, moment in sorted(silent):
        out.append(f"{card} is accepted by the engine and does nothing at {moment}, where together.tsv lists it")
    for key, row in rows.items():
        if row["kind"] != "none" or row["gap"]:
            if key not in said:
                what = "gap" if row["gap"] else f"decision ({row['kind']}, {row['when']})"
                out.append(f"{key[0]} is accepted by the engine and engine.tsv has no line for its {what} {key[1]}")
    for card, names in steps.items():
        out += [f"{card}: the code asks {n} and no row accounts for it" for n in sorted(names) if (card, n) not in used]
    return out


def draft(tables: dict[str, list[dict[str, str]]], lines: list[dict[str, str]], built: dict[str, str]) -> list[str]:
    """A guess for each row without a line: the pauses in order for the choices of the card itself, the
    window of its moment for the rest."""
    have = {(r["card"], r["n"]) for r in lines}
    out = []
    for table in tables.values():
        left: dict[str, list[Pause]] = {}
        for r in table:
            card = r["card"]
            if card not in built or r["kind"] == "none" and not r["gap"]:
                continue
            todo = left.setdefault(card, pauses(built[card]))
            window = MOMENTS.get(r["when"])
            at = f"step:{todo.pop(0).name}" if r["kind"] != "react" and todo else f"window:{window}" if window else "?"
            if (card, r["n"]) not in have:
                out.append("\t".join([card, r["n"], at, "?" if r["gap"] else "", ""]))
    return out


def together_problems(tables: dict[str, list[dict[str, str]]], together: list[dict[str, str]]) -> list[str]:
    known = {r["card"] for x, t in tables.items() if x != RULES for r in t}
    out, listed = [], set()
    for r in together:
        key = (r["card"], r["moment"])
        if r["moment"] not in MOMENTS or r["card"] not in known or r["turn"] not in TURN:
            out.append(f"{r['at']}: unknown moment, card or turn")
        if key in listed:
            out.append(f"{r['at']}: {r['card']} stands twice at {r['moment']}")
        listed.add(key)
    for x, table in tables.items():
        for r in table if x != RULES else []:
            if r["kind"] != "none" and r["when"] in WHEN_IS_MOMENT and (r["card"], r["when"]) not in listed:
                out.append(f"{r['at']}: {r['card']} has a decision at {r['when']} and together.tsv does not list it there")
    return out


def class_of(r: dict[str, str]) -> str:
    return next((name for name, test in CLASSES if test(r, r["among"])), "?")


def load(root: Path) -> tuple[dict[str, list[dict[str, str]]], list[str]]:
    folder = root / "data/decisions"
    by_expansion: dict[str, list[str]] = {}
    for card, slug in cards(root).items():
        by_expansion.setdefault(slug.split("/")[0], []).append(card)
    tables, out = {}, []
    for name, own in {**by_expansion, RULES: []}.items():
        path = folder / f"{name}.tsv"
        if not path.exists():
            out.append(f"data/decisions/{name}.tsv is missing ({len(own)} cards)")
            continue
        tables[name] = read_tsv(path, COLUMNS)
        out += table_problems(tables[name], name, own)
    return tables, out


def problems(root: Path) -> list[str]:
    try:
        tables, out = load(root)
        together = read_tsv(root / "data/decisions/together.tsv", TOGETHER_COLUMNS)
        lines = read_tsv(root / "data/decisions/engine.tsv", ENGINE_COLUMNS)
    except Problem as e:
        return [str(e)]
    out += together_problems(tables, together)
    return out + engine_problems(tables, together, lines, *engine(root))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for flag in ("--asks", "--differences", "--draft", "--classes"):
        parser.add_argument(flag, action="store_true")
    args = parser.parse_args()
    if args.asks:
        built, turn = engine(ROOT)
        for name in turn:
            print(f"turn structure\t{name}")
        for card, text in built.items():
            for p in pauses(text):
                print(f"{card}\t{p.step}\t{p.name}\t{p.answer}")
        return 0
    if args.differences or args.draft:
        tables, _ = load(ROOT)
        path = ROOT / "data/decisions/engine.tsv"
        lines = read_tsv(path, ENGINE_COLUMNS) if path.exists() else []
        if args.draft:
            print("\n".join(draft(tables, lines, engine(ROOT)[0])))
        for r in lines if args.differences else []:
            if r["why"]:
                print(f"{r['card']}\t{r['n']}\t{r['why']}")
        return 0
    if args.classes:
        tables, _ = load(ROOT)
        of: dict[str, list[str]] = {name: [] for name, _ in CLASSES}
        for x, table in tables.items():
            for r in table:
                if r["kind"] != "none":
                    of[class_of(r)].append(f"{r['card']} {r['n']}")
        of["order-due"] += [r["card"] for r in read_tsv(ROOT / "data/decisions/together.tsv", TOGETHER_COLUMNS)]
        for name, rows in of.items():
            print(f"{name}\t{len(rows)}\t{'; '.join(rows)}")
        return 0
    found = problems(ROOT)
    for p in found:
        print(p, file=sys.stderr)
    tables, _ = load(ROOT)
    rows = [r for t in tables.values() for r in t]
    kinds = Counter(r["kind"] for r in rows)
    print(f"{len(rows) - kinds['none']} decisions of {len({r['card'] for r in rows})} cards and rules, {kinds['none']} rows without one")
    print("decisions: " + (f"{len(found)} problems" if found else "ok"))
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
