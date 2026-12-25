#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""The ceiling of the engine's two capacities that grow with the kingdom, from data/cards.

This is a CEILING under a conservative rule, not the capacity and not the alarm. STACK_CAP holds
it; IN_PLAY_CAP is set below it on purpose (docs/design/engine-architecture.md, the capacity of
in-play records). The alarm that tells when they stop being enough is the Rust test
`no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` in engine/src/setup.rs, which reads
the rows of the cards the engine runs.

A conservative rule that reads no card text (docs/design/engine-architecture.md, the section
on the capacity of in-play records):

- every copy of a card with a type in PLAYABLE may pin one in-play record and may play another
  card, so it adds one record and one level of the chain of plays;
- a copy of a Command card adds a second level: it can play a Supply card where it lies, and
  that card is not in play, so the same pile can appear again further down the chain;
- a kingdom is the worst PILES kingdom piles of the expansion (or of the whole game), with the
  non-Supply cards linked to them by `[pile].group`, the Ruins when one of them is a Looter,
  and every non-Supply group the data links to no kingdom pile (ALWAYS).

Copies come from `count`; else from COUNTS (rulebook contents lists, or a stated allowance);
else a one-card pile holds 10, or VICTORY cards for that many players when it is a Victory
pile, and each card of a pile of several cards is one copy.

It also prints the most cards one game holds for two, three and four players under the data's
counts, against DECK_CAP (engine/src/zones.rs): the base supply (the starting decks come out of
it) with the Potion, Platinum and Colony piles, the worst PILES kingdom piles by cards with the
non-Supply cards linked to them, the non-Supply groups linked to no pile, and the Ruins when a
Looter is among them.

`deck_bound` is the bound DECK_CAP is chosen from: the most cards a two-player game (the engine
runs two players, Player::COUNT) can hold, by the rules listed at DECK_BOUND_RULES below. It is
an upper bound that reads no card text, so it is not tight; it leaves out the Black Market deck,
whose size no rule fixes.

`--check` exits non-zero when the tables the Rust test uses (WORST and BEYOND in
engine/src/setup.rs) no longer match the data, so a new expansion or a changed count makes
them stale in CI here, and when DECK_CAP or the deck positions of an encoded row (`DECK` in
engine/src/encode.rs) are below `deck_bound` (a new card or a changed count that raises the bound
must raise both with it). It does not compare the in-play ceiling with
the caps.
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PLAYABLE = {"Action", "Duration", "Night", "Reaction", "Treasure"}
PILES = 12
# Piles a `Kingdom` holds: ten and a bane. The twelfth pile of PILES goes to BEYOND.
KINGDOM_PILES = 11
VICTORY = {2: 8, 3: 12, 4: 12}
# The pile sizes `kingdom_pile_size` (engine/src/setup.rs) knows beside 10 and 8.
KINGDOM_PILE_SIZE = {"Rats": 20, "Port": 12}
PLAYERS = (2, 3, 4)
# Copies the data does not give. Each line names its source.
COUNTS = {
    # Dominion-Rules-DarkAges, contents list.
    "Madman": 10, "Mercenary": 10, "Necropolis": 6, "Hovel": 6, "Overgrown Estate": 6,
    "Abandoned Mine": 10, "Ruined Library": 10, "Ruined Market": 10, "Ruined Village": 10,
    "Survivors": 10,
    # Dominion-Adventures-Rules, contents list: 5 of each upgrade.
    "Treasure Hunter": 5, "Warrior": 5, "Hero": 5, "Soldier": 5, "Fugitive": 5, "Disciple": 5,
    # Dominion-Nocturne-Rules, contents list: 42 Heirlooms over 7 kinds, 10 Bats.
    "Bat": 10, "Cursed Gold": 6, "Goat": 6, "Haunted Mirror": 6, "Lucky Coin": 6,
    "Magic Lamp": 6, "Pasture": 6, "Pouch": 6,
    # DomPlunder, contents list: 15 Loot cards, 2 of each.
    **{n: 2 for n in ["Amphora", "Doubloons", "Endless Chalice", "Figurehead", "Hammer", "Insignia",
                      "Jewels", "Orb", "Prize Goat", "Puzzle Box", "Sextant", "Shield", "Spell Scroll",
                      "Staff", "Sword"]},
    # No rulebook of Cornucopia & Guilds is supplied: allowance of one pile each.
    "Coronet": 10, "Courser": 10, "Demesne": 10, "Housecarl": 10, "Huge Turnip": 10, "Renown": 10,
}
# Engine players: Player::COUNT in engine/src/ids.rs (--check reads it).
ENGINE_PLAYERS = 2
# Kingdom cards whose Setup adds one more pile to the game (the bane of Young Witch, the pile
# Ferryman adds). Neither is in a rulebook this repository holds for its second edition; the data
# carries no setup rule, so these are read from the cards' known behaviour and each adds one pile.
PILE_ADDERS = ("Young Witch", "Ferryman")
# The Prophecy that sets aside ten more Kingdom piles at Setup (Divine Wind). Same source note.
DIVINE_WIND = "Divine Wind"
# Cards a landscape sets aside at Setup outside every pile: Way of the Mouse sets aside one card.
MOUSE_CARDS = 1
DECK_BOUND_RULES = """\
- Two players. Supply: Copper, Silver, Gold, Potion and Platinum at the data's `count`; Estate,
  Duchy, Province and Colony at the Victory size for two players (8), with 3 Estates a player in
  the starting decks on top; Curse 10 for each player after the first.
- Kingdom: the ten largest piles, a pile being its cards (`copies`) and the non-Supply cards
  linked to it by `[pile].group` (Heirlooms, Madman, Mercenary, Bat, the Rewards, the Traveller
  upgrades, Zombies); each card that adds a pile (PILE_ADDERS) takes one of the ten and adds one
  more pile of any kind; Divine Wind, when the data has it, adds ten more piles.
- Non-Supply groups linked to no kingdom pile: all of them at the data's count, with no kingdom
  card needed to bring them in (that link is a known gap of the data). Ruins are 10 for each
  player after the first. Shelters add nothing: they replace the starting Estates, which are
  counted above. Heirlooms replace Coppers that go back to the pile, so a game counts them on top
  of 60 Coppers; the data's per-kind count (6) is used.
- Way of the Mouse sets aside one card (MOUSE_CARDS).
- Not counted: the Black Market deck (no rule gives its size; the unit that runs Black Market adds
  it).
"""
CAPS = {
    "IN_PLAY_CAP": "engine/src/zones.rs",
    "STACK_CAP": "engine/src/state.rs",
    "DECK_CAP": "engine/src/zones.rs",
}


def load(root: Path) -> list[dict]:
    return [tomllib.loads(p.read_text(encoding="utf-8")) for p in sorted(root.glob("*/*.toml"))]


def copies(card: dict, pile_size: int, players: int) -> int:
    count = card.get("pile", {}).get("count")
    if count:
        return count
    if card["id"] in COUNTS:
        return COUNTS[card["id"]]
    if pile_size > 1:
        return 1
    return VICTORY[players] if "Victory" in card["types"] else 10


def weight(cards: list[dict], pile_size: int, players: int) -> tuple[int, int]:
    """Records and chain levels of these cards: (copies that may pin, levels they add)."""
    records = levels = 0
    for c in cards:
        if PLAYABLE & set(c["types"]):
            n = copies(c, pile_size, players)
            records += n
            levels += n * (2 if "Command" in c["types"] else 1)
    return records, levels


def needs(cards: list[dict], expansion: str | None, players: int, piles_in: int = PILES) -> dict:
    mine = [c for c in cards if expansion is None or c["expansion"] == expansion]
    piles: dict[str, list[dict]] = defaultdict(list)
    for c in mine:
        if c["kind"] == "kingdom":
            piles[c["kingdom_pile"]].append(c)
    groups: dict[str, list[dict]] = defaultdict(list)
    for c in cards:
        if c["kind"] in ("non_supply", "special_supply"):
            groups[c.get("pile", {}).get("group", c["id"])].append(c)
    kingdom_groups = {c.get("pile", {}).get("group") for c in cards if c["kind"] == "kingdom"}
    ruins = groups.pop("Ruins")
    always = [g for name, g in groups.items() if name not in kingdom_groups]
    always = [g for g in always if expansion is None or g[0]["expansion"] == expansion]

    def pile_weight(members: list[dict]) -> tuple[int, int]:
        r, lv = weight(members, len(members), players)
        linked = {m.get("pile", {}).get("group") for m in members} - {None}
        for g in linked:
            gr, gl = weight(groups.get(g, []), 1, players)
            r, lv = r + gr, lv + gl
        return r, lv

    ranked = sorted(((pile_weight(m), name) for name, m in piles.items()), reverse=True)
    worst = ranked[:piles_in]
    if any("Looter" in c["types"] for c in mine):
        always.append(ruins)
    extra = [weight(g, 1, players) for g in always]
    records = 1 + sum(w[0] for w, _ in worst) + sum(e[0] for e in extra)
    levels = sum(w[1] for w, _ in worst) + sum(e[1] for e in extra)
    def card_of(members: list[dict]) -> dict:
        return max(members, key=lambda m: (bool(PLAYABLE & set(m["types"])), "Command" in m["types"], m["id"]))

    return {
        "piles": [n for _, n in worst],
        "cards": [card_of(piles[n]) for _, n in worst],
        "records": records,
        "levels": levels,
        "always": sorted(g[0].get("pile", {}).get("group", g[0]["id"]) for g in always),
    }


def cards_in_game(cards: list[dict], players: int) -> int:
    """The most cards one game holds: the base supply (the starting decks come out of it: 7
    Coppers and 3 Estates a player), the worst PILES
    kingdom piles by cards (each with the non-Supply cards linked to it), the non-Supply groups
    linked to no pile, and the Ruins when a Looter is among them. The Potion, Platinum and
    Colony piles are counted whatever the kingdom."""
    v = VICTORY[players]
    base = 60 + 40 + 30 + (v + 3 * players) + v + v + 10 * (players - 1) + 12 + v + 16
    piles: dict[str, list[dict]] = defaultdict(list)
    groups: dict[str, list[dict]] = defaultdict(list)
    for c in cards:
        if c["kind"] == "kingdom":
            piles[c["kingdom_pile"]].append(c)
        elif c["kind"] in ("non_supply", "special_supply"):
            groups[c.get("pile", {}).get("group", c["id"])].append(c)

    def total(members: list[dict], pile_size: int) -> int:
        return sum(copies(m, pile_size, players) for m in members)

    def pile_total(members: list[dict]) -> int:
        linked = {m.get("pile", {}).get("group") for m in members} - {None}
        return total(members, len(members)) + sum(total(groups.get(g, []), 1) for g in linked)

    kingdom_groups = {c.get("pile", {}).get("group") for c in cards if c["kind"] == "kingdom"}
    ruins = groups.pop("Ruins")
    always = sum(total(g, 1) for name, g in groups.items() if name not in kingdom_groups)
    worst = sorted((pile_total(m) for m in piles.values()), reverse=True)[:PILES]
    looter = any("Looter" in c["types"] for c in cards if c["kind"] == "kingdom")
    return base + sum(worst) + always + (total(ruins, 1) if looter else 0)


def deck_bound(cards: list[dict], players: int = ENGINE_PLAYERS) -> dict:
    """The most cards one `players`-player game can hold, by DECK_BOUND_RULES, with its parts."""
    by_id = {c["id"]: c for c in cards}
    box = lambda name: by_id[name]["pile"]["count"]  # noqa: E731
    v = VICTORY[players]
    supply = (sum(box(n) for n in ("Copper", "Silver", "Gold", "Potion", "Platinum"))
              + 4 * v + 3 * players + 10 * (players - 1))
    piles: dict[str, list[dict]] = defaultdict(list)
    groups: dict[str, list[dict]] = defaultdict(list)
    for c in cards:
        if c["kind"] == "kingdom":
            piles[c["kingdom_pile"]].append(c)
        elif c["kind"] in ("non_supply", "special_supply"):
            groups[c.get("pile", {}).get("group", c["id"])].append(c)

    def total(members: list[dict], size: int) -> int:
        return sum(copies(m, size, players) for m in members)

    def pile_total(members: list[dict]) -> int:
        linked = {m.get("pile", {}).get("group") for m in members} - {None}
        return total(members, len(members)) + sum(total(groups.get(g, []), 1) for g in linked)

    sizes = {name: pile_total(m) for name, m in piles.items()}
    adders = {a: sizes.pop(a) for a in PILE_ADDERS}
    slots = KINGDOM_PILES - 1 + (10 if DIVINE_WIND in by_id else 0)
    ranked = sorted(sizes.items(), key=lambda kv: (-kv[1], kv[0]))[:slots]
    kingdom = sum(n for _, n in ranked) + sum(adders.values())
    linked_groups = {c.get("pile", {}).get("group") for c in cards if c["kind"] == "kingdom"}
    groups.pop("Shelters")
    ruins = groups.pop("Ruins")
    loose = {g: total(m, 1) for g, m in groups.items() if g not in linked_groups}
    parts = {
        "supply and starting decks": supply,
        f"kingdom piles ({slots} largest, and {len(adders)} that add a pile)": kingdom,
        "non-Supply groups linked to no pile": sum(loose.values()),
        "Ruins": 10 * (players - 1),
        "Way of the Mouse": MOUSE_CARDS,
    }
    return {"total": sum(parts.values()), "parts": parts, "piles": [n for n, _ in ranked],
            "loose": loose, "ruins_in_data": total(ruins, 1)}


def rust_const(path: str, pattern: str) -> str:
    m = re.search(pattern, (ROOT / path).read_text(encoding="utf-8"), re.S)
    if not m:
        sys.exit(f"{pattern} not found in {path}")
    return m.group(1)


def cap(name: str) -> int:
    return int(rust_const(CAPS[name], rf"const {name}: usize = (\d+);"))


def beyond(full: dict) -> tuple[list[str], int, int]:
    """What `Kingdom::pinned_bound_in` and `stack_bound_in` cannot see of the full game's worst
    kingdom when each of its first KINGDOM_PILES piles is one card with `pins` 1 (`in_place` for a Command card) of
    `kingdom_pile_size` copies (8 for a Victory card, Rats 20, Port 12, else 10): the records and levels
    past it."""
    cards = full["cards"][:KINGDOM_PILES]
    size = [KINGDOM_PILE_SIZE.get(c["id"], 8 if "Victory" in c["types"] else 10) for c in cards]
    levels = [2 if "Command" in c["types"] else 1 for c in cards]
    records = 1 + sum(size)
    chain = sum(n * lv for n, lv in zip(size, levels))
    return [c["id"] for c in cards], full["records"] - records, full["levels"] - chain


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--root", type=Path, default=ROOT / "data/cards")
    ap.add_argument("--check", action="store_true", help="fail when WORST or BEYOND in setup.rs are stale")
    ap.add_argument("--piles", type=int, default=PILES, help="kingdom piles in the worst kingdom")
    ap.add_argument("--no-treasure", action="store_true", help="the brief's rule: Treasures play nothing")
    ap.add_argument("--stack-base", type=int, default=0, help="frames below the chain (STACK_BASE in setup.rs)")
    args = ap.parse_args()
    if args.no_treasure:
        PLAYABLE.discard("Treasure")
    print("CEILING under the conservative rule, not the capacity: the alarm for IN_PLAY_CAP and STACK_CAP "
          "is the Rust test no_legal_kingdom_of_the_accepted_cards_passes_a_capacity (engine/src/setup.rs)")
    cards = load(args.root)
    expansions = sorted({c["expansion"] for c in cards if c["kind"] == "kingdom"})
    print("expansion | records 2p | records 4p | levels 2p | levels 4p | worst piles (2p)")
    for e in [*expansions, None]:
        two, four = needs(cards, e, 2, args.piles), needs(cards, e, 4, args.piles)
        print(f"{e or 'full game'} | {two['records']} | {four['records']} | {two['levels']} | {four['levels']} | "
              f"{', '.join(two['piles'])}")
    full = max((needs(cards, None, n, args.piles) for n in (2, 4)), key=lambda f: (f["records"], f["levels"]))
    print(f"non-Supply groups linked to no kingdom pile, always counted: {', '.join(full['always'])}")
    records, frames = full["records"], full["levels"] + args.stack_base
    caps = {name: cap(name) for name in CAPS}
    print(f"full game ceiling: {records} records (IN_PLAY_CAP {caps['IN_PLAY_CAP']}), "
          f"{frames} {'frames' if args.stack_base else 'chain levels (frames need --stack-base 7: the setup.rs ceiling, 478)'} "
          f"(STACK_CAP {caps['STACK_CAP']})")
    per_game = {n: cards_in_game(cards, n) for n in PLAYERS}
    print("cards in one game, the most under the data's counts (DECK_CAP {}): {}".format(
        caps["DECK_CAP"], ", ".join(f"{n} players {c}" for n, c in per_game.items())))
    bound = deck_bound(cards)
    print(f"deck bound, {ENGINE_PLAYERS} players (DECK_CAP {caps['DECK_CAP']}): at most {bound['total']} cards")
    for what, n in bound["parts"].items():
        print(f"  {what}: {n}")
    print(f"  largest piles: {', '.join(bound['piles'])}")
    print(f"  non-Supply groups counted in full: {', '.join(f'{g} {n}' for g, n in bound['loose'].items())}")
    print("  not counted: the Black Market deck")
    ids, past_records, past_levels = beyond(full)
    print(f"setup.rs WORST = {ids}, BEYOND = ({past_records}, {past_levels})")
    if not args.check:
        return 0
    bad = []
    worst = re.findall(r'"([^"]+)"', rust_const("engine/src/setup.rs", r"const WORST: \[&str; \d+\] = \[(.*?)\];"))
    past = rust_const("engine/src/setup.rs", r"const BEYOND: \(usize, usize\) = \((\d+, \d+)\);")
    if worst != ids or past != f"{past_records}, {past_levels}":
        bad.append("WORST or BEYOND in engine/src/setup.rs differ from the line above: copy them there")
    players = int(rust_const("engine/src/ids.rs", r"pub const COUNT: usize = (\d+);"))
    if players != ENGINE_PLAYERS:
        bad.append(f"Player::COUNT is {players}: ENGINE_PLAYERS in this script is {ENGINE_PLAYERS}")
    if caps["DECK_CAP"] < bound["total"]:
        bad.append(f"DECK_CAP {caps['DECK_CAP']} is below the deck bound {bound['total']}: raise it in engine/src/zones.rs")
    row = int(rust_const("engine/src/encode.rs", r"pub const DECK: usize = (\d+);"))
    if row < bound["total"]:
        bad.append(f"encode::DECK {row} is below the deck bound {bound['total']}: raise it, with a new encoding version")
    for b in bad:
        print(b, file=sys.stderr)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
