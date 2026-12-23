#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
"""Which cards the engine does not run yet, and what of the kernel each one waits for.

The cards are the files of data/cards. A card is built when the engine has its card file
(`engine/src/cards/<expansion>/<slug>.rs`): setup accepts exactly those, and `build.rs` makes the
registry from them. The card files are read from git refs, so the open branches count too.

NEEDS says for each card that is not built which parts of the kernel it waits for. The parts are
the units of docs/design/kernel-extensions.md; their first letter is the mechanism. LANES holds the
units in the order they are built: three at a time, one of each lane, and a round is over when its
three are. A card's mechanism is that of the last part it waits for: the card opens with that unit.

    uv run tools/cards/kernel_list.py            # the tables of the design document
    uv run tools/cards/kernel_list.py --check    # every card is built or in NEEDS, and once
    uv run tools/cards/kernel_list.py --order    # cards opened in each round, and one unit after the
                                                 # other; whether moving one unit opens cards sooner
    uv run tools/cards/kernel_list.py --ref HEAD # what one ref has built

The names in NEEDS come from the grouping of each expansion's rules, read, not built: a card unit
that finds a card misplaced moves it here.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tomllib
from collections import Counter, defaultdict
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
CARD_FILES = "engine/src/cards/"
# main and the branches of the open pull requests and running units.
REFS = (
    "origin/main",
    "origin/m2/batch-2",
    "origin/m2/cornucopia-a",
    "origin/m2/renaissance-rising-a",
    "m2/allies-a",
)
# Cards of a running unit whose card files are not on its branch yet (briefs/m2-allies-a.md).
RUNNING = ("Modify", "Carpenter", "Specialist", "Courier", "Barbarian")

# The units by the files they mostly write: windows and turn (turn.rs, state.rs), zones and setup
# (zones.rs, setup.rs), counters and landscapes (state.rs's tokens, encode.rs).
LANES = ("L1 T L2 A P O H E".split(), "Z2 M1 M2 X1 D B X2 Z1".split(), "K1 R1 R2 R3 C K2".split())
MECHANISMS = {
    "-": "カードのファイルだけ、または小さい動詞",
    "L": "聞き手の表",
    "T": "動いた札の行き先",
    "C": "値段と種別の計算",
    "P": "フェイズの境目",
    "K": "使うトークンと支払い",
    "Z": "脇の札と追放",
    "M": "順のある山",
    "B": "山とランドスケープの上のトークン",
    "X": "準備で加わる山、返却、交換",
    "R": "持ち主のあるランドスケープ",
    "O": "手番でない人の使用",
    "H": "ターンの記録",
    "A": "使い直しと別の場所からの使用",
    "D": "山札の順と名指し",
    "E": "追加ターンと終わり",
}
# A unit that uses what another one builds.
AFTER = {"L2": ("L1",), "O": ("L2",), "X2": ("X1", "P"), "R2": ("R1", "K1"), "R3": ("R1",), "M2": ("M1",)}

Lanes = tuple[list[str], ...]

# `parts: cards`. "-" waits for nothing but a card file and at most a small verb. Cards that come
# into a game together (a split pile, a Traveller line, the Loot, a card and its Heirloom) wait for
# what any of them waits for.
NEEDS = """
-: Alms; Bonfire; Expedition; Quest; Scouting Party; Raze; Storyteller; Scrying Pool; Capital City; Feodum
-: Donate; Annex; Bandit Fort; Fountain; Keep; Museum; Obelisk; Orchard; Palace; Tower; Triumphal Arch; Wall; Wolf Den
-: Engineer; Forum; Border Village; Farmland; Nomads; Inn; Souk; Bridge; Mining Village; Alliance; Bargain
-: Demand; Desperation; Enhance; Gamble; March; Populate; Ride; Stampede; Toil; Way of the Butterfly
-: Way of the Goat; Way of the Horse; Way of the Monkey; Way of the Mule; Way of the Otter; Way of the Pig
-: Animal Fair; Hostelry; Snowy Village; Bard; Cobbler; Conclave; Cursed Village; Fool; Lost in the Woods
-: Lucky Coin; Idol; Pixie; Goat; Raider; Shepherd; Pasture; Skulk; Tragic Hero; Cabin Boy; Crew; Fortune Hunter
-: Bury; Maelstrom; Dismantle; Envoy; Governor; Marchland; Investment; Mint; Experiment; Inventor
-: Mountain Village; Change; Craftsman; Gold Mine; Imperial Envoy; Litter; Root Cellar; Snake Witch; Asceticism
-: Credit; Practice

L1: Galleria; Charm; Groundskeeper; Haggler; Collection; Hoard; Priest; Livery; Kiln
L1 A: Daimyo
L1 H: Cauldron
L1 T: Travelling Fair; Tiara; Tracker; Pouch; Way of the Seal; Mining Road; Mirror; Rush
L1 Z2: Cargo Ship; Deliver

L2: Blessed Village; Haunted Woods; Hireling; Swamp Hag; Highwayman; Skirmisher; Enchantress; Corsair
L2: Lighthouse; Monkey; Abundance; Frigate; Landing Party; Secluded Shrine; Samurai
L2 A: Flagship
L2 H: Taskmaster
L2 K1: Footpad; Patron
L2 T: Sailor; Guardian
L2 X1: Urchin
L2 Z1: Gatekeeper; Invest
L2 K1 C: Bridge Troll
L2 T Z2: Blockade

T: Fortress; Graverobber; Rogue; Berserker; Tunnel; Lurker; Den of Sin; Ghost Town; Night Watchman
T: Buried Treasure; Gondola; Siren; Shaman; Fawning; Nearby; Pious; Rich; Scrounge; Watchtower
T H: Messenger
T Z2: Farmhands; Faithful Hound; Hasty; Summon

P: Wine Merchant; Alchemist; Herbalist; Merchant Camp; Capital; Scheme; Way of the Frog; Friendly; Shy
P: Launch; Walled Village; Improve; Treasury; Cavalry
P K1: Merchant Guild
P T: Villa; Continue
P X1: Hermit; Madman
P Z2: Trickster; Tireless

C: Fisherman; Charlatan; Grand Market; Peddler; Quarry
C H: Destrier; Wayfarer

K1: Ball; Borrow; Raid; Pilgrimage; Giant; Ranger; Relic; Butcher; Candlestick Maker; Plaza; Baker
K1: Acting Troupe; Ducat; Lackeys; Recruiter; Sculptor; Silk Merchant; Spices; Villain

K2: Stonemason; Farrier; Herald
K2 A: Infirmary

Z1: Banish; Enclave; Transport; Way of the Camel; Way of the Worm; Bounty Hunter; Camel Train; Cardinal; Coven
Z1: Displace; Sanctuary; Stockpile

Z2: Gear; Save; Archive; Delay; Reap; Way of the Turtle; Crypt; Cage; Grotto; Quartermaster; Patient; Prepare
Z2: Church; Research; Foresight
Z2 A: Royal Galley; Mastermind; Prince

M1: Settlers; Bustling Village; Catapult; Rocks; Patrician; Emporium; Sauna; Avanto; Crumbling Castle
M1: Grand Castle; Haunted Castle; Humble Castle; King's Castle; Opulent Castle; Small Castle; Sprawling Castle
M1 A: Town Crier; Blacksmith; Miller; Elder
M1 D: Herb Gatherer; Acolyte; Sibyl; Sorceress
M1 E: Old Map; Sunken Treasure; Distant Shore; Voyage
M1 O: Gladiator; Fortune
M1 Z2: Plunder; Encampment
M1 L2 T: Warlord; Battle Plan; Archer; Territory
M1 P L2: Garrison; Hill Fort; Stronghold; Tent
M1 K1 D T E R2: Conjurer; Sorcerer; Student; Lich

M2: Abandoned Mine; Ruined Library; Ruined Market; Ruined Village; Survivors; Cultist; Dame Anna; Dame Josephine
M2: Dame Molly; Dame Natalie; Dame Sylvia; Sir Bailey; Sir Destry; Sir Martin; Sir Michael; Sir Vander
M2 D: Black Market
M2 T: Death Cart
M2 X1: Marauder
M2 L2 T Z2: Cutthroat; Search; Endless Chalice; Insignia; Jewelled Egg; Pickaxe; Sack of Loot; Foray; Invasion
M2 L2 T Z2: Looting; Peril; Prosper; Cursed; Amphora; Doubloons; Figurehead; Hammer; Jewels; Orb; Prize Goat
M2 L2 T Z2: Sextant; Shield; Spell Scroll; Staff; Sword; Wealthy Village; Puzzle Box

B: Lost Arts; Pathfinding; Plan; Seaway; Training; Aqueduct; Arena; Basilica; Battlefield; Colonnade
B: Defiled Shrine; Tax; Farmers' Market; Temple; Wild Hunt
B C: Ferry
B H: Baths; Labyrinth

X1: Swap; Young Witch; Bandit Camp; Pillage; Spoils; Hovel; Necropolis; Overgrown Estate; Imp; Leprechaun
X1: Magic Lamp; Secret Cave; Wish; Tormentor; Inherited; Colony; Platinum
X1 A: Necromancer; Zombie Apprentice; Zombie Mason; Zombie Spy
X1 H: Devil's Workshop
X1 L2: Mercenary
X1 T: Ferryman
X1 A Z2: Exorcist; Ghost; Haunted Mirror; Cemetery
X1 K1 C A: Courser; Demesne; Housecarl; Joust; Huge Turnip; Renown; Coronet

X2: Vampire; Bat; Trader
X2 T: Changeling
X2 A B: Peasant; Soldier; Fugitive; Disciple; Teacher
X2 H L2: Champion; Page; Hero; Warrior; Treasure Hunter

R1: Border Guard; Flag; Flag Bearer; Horn; Lantern; Barracks; Cathedral; City Gate; Crop Rotation; Fair; Sewers
R1: Silos
R1 A: Citadel; Piazza
R1 B: Sinister Plot
R1 C: Canal; Capitalism
R1 D: Star Chart
R1 E: Fleet
R1 K1: Swashbuckler; Treasure Chest; Academy; Guildhall
R1 L2: Road Network
R1 T: Key; Treasurer; Innovation
R1 P K1: Exploration; Pageant

R2: Broker; Emissary; Importer; Underling; Architects' Guild; Band of Nomads; Cave Dwellers; Circle of Witches
R2: City-state; Coastal Haven; Crafters' Guild; Desert Guides; Fellowship of Scribes; Forest Dwellers
R2: Gang of Pickpockets; League of Bankers; League of Shopkeepers; Market Towns; Mountain Folk; Peaceful Cult
R2: Plateau Shepherds; Trappers' Lodge; Woodworkers' Guild
R2 B: Family of Inventors
R2 D: Order of Astrologers; Order of Masons
R2 E: Island Folk
R2 L1: Guildmaster
R2 T: Sycophant
R2 Z2: Contract
R2 L1 T: Bauble

R3: Kitsune; Mountain Shrine; Poet; Rustic Village; Tea House; Bureaucracy; Great Leader; Growth; Kind Emperor
R3: Sickness; Approaching Army
R3 B: Harsh Winter
R3 C: Enlightenment; Flourishing Trade
R3 E: Divine Wind
R3 H: River Shrine; Good Harvest
R3 T: Progress
R3 X1: Panic
R3 Z2: Biding Time; Rapid Expansion

O: Caravan Guard; Duplicate; Diplomat; Masquerade; Fool's Gold; Guard Dog; Black Cat; Falconer; Sheepdog
O: Village Green; Mapmaker; Stowaway; Pirate; Sacred Grove; Mountain Pass
O T: Sleigh; Trail; Weaver

H: Conspirator; Smugglers; Conquest; Triumph; Commerce; Goatherd; Monastery; Harbor Village; Kintsugi
H: Receive Tribute

A: Golem; Counterfeit; Procession; Clerk; Crystal Ball; Crown; Inspiring; Captain; Scepter; Way of the Chameleon
A: Riverboat

D: Apothecary; Journeyman; Mystic; Rebuild; Patrol; Secret Passage; Pursue; War Chest; Avoid; Fated; Stash
D A: Alley; Fishmonger; Ninja; Ronin; Tanuki

E: Mission; Seize the Day; Journey
"""


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=REPO_ROOT, capture_output=True, text=True, check=True).stdout


def cards() -> dict[str, dict]:
    """Every card of the database by its id."""
    read = (tomllib.loads(f.read_text()) | {"slug": f"{f.parent.name}/{f.stem}"} for f in DATA.glob("*/*.toml"))
    return {c["id"]: c for c in sorted(read, key=lambda c: c["slug"])}


DATA = REPO_ROOT / "data/cards"


def built(refs: list[str], all_cards: dict[str, dict]) -> dict[str, str]:
    """Card id to the first of `refs` that has its card file."""
    by_slug = {c["slug"].replace("-", "_"): name for name, c in all_cards.items()}
    out: dict[str, str] = {}
    for ref in refs:
        if not git("for-each-ref", f"refs/remotes/{ref}", f"refs/heads/{ref}") and ref != "HEAD":
            print(f"{ref}: no such branch, so its cards do not count as built", file=sys.stderr)
            continue
        for path in git("ls-tree", "-r", "--name-only", ref, CARD_FILES).split():
            slug = path.removeprefix(CARD_FILES).removesuffix(".rs")
            if slug != "mod":
                out.setdefault(by_slug[slug], ref)
    return out


def needs() -> list[tuple[str, frozenset[str]]]:
    """(card, the parts it waits for), in the order written."""
    out = []
    for line in filter(None, NEEDS.splitlines()):
        parts, _, names = line.partition(": ")
        out += [(name, frozenset(parts.split()) - {"-"}) for name in names.split("; ")]
    return out


def rounds(lanes: Lanes) -> dict[str, int]:
    """The round of each unit, from 1; 0 for a card that waits for none."""
    return {"-": 0} | {u: i for lane in lanes for i, u in enumerate(lane, 1)}


def last(parts: frozenset[str], at: dict[str, int]) -> str:
    """The part built last; of one round, that of the later lane."""
    return max((p for p in reversed(at) if p in parts), key=lambda p: at[p], default="-")


def broken(lanes: Lanes) -> list[str]:
    at = rounds(lanes)
    return [f"{u} is not after {b}" for u, before in AFTER.items() for b in before if at[b] >= at[u]]


def problems(all_cards: dict[str, dict], done: dict[str, str]) -> list[str]:
    listed = Counter(name for name, _ in needs())
    out = [f"{name}: listed {n} times" for name, n in listed.items() if n > 1]
    out += [f"{name}: not a card of data/cards" for name in [*listed, *RUNNING] if name not in all_cards]
    out += [
        f"{name}: neither built, running nor listed" for name in all_cards if name not in {*done, *listed, *RUNNING}
    ]
    out += [f"{name}: listed and running" for name in RUNNING if name in listed]
    parts = {p for _, ps in needs() for p in ps}
    out += [
        f"{p}: a part that LANES and the cards do not both name" for p in parts ^ {u for lane in LANES for u in lane}
    ]
    return out + broken(LANES)


def waiting(lanes: Lanes, todo: list[frozenset[str]]) -> float:
    """Mean number of rounds a card waits for."""
    at = rounds(lanes)
    return sum(at[last(ps, at)] for ps in todo) / len(todo)


def one_move(lanes: Lanes) -> list[Lanes]:
    """Every order with one unit moved inside its lane that keeps AFTER."""
    out = []
    for i, lane in enumerate(lanes):
        for u in lane:
            rest = [x for x in lane if x != u]
            for j in range(len(lane)):
                out.append((*lanes[:i], rest[:j] + [u] + rest[j:], *lanes[i + 1 :]))
    return [lanes for lanes in out if not broken(lanes)]


def print_opened(at: dict[str, int], todo: list[frozenset[str]]) -> None:
    opened = Counter(at[last(ps, at)] for ps in todo)
    total = 0
    for r in sorted(set(at.values())):
        total += opened[r]
        print(f"  {r:2} {' '.join(u for u in at if at[u] == r):10} opens {opened[r]:3}  total {total:3}")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ref", action="append", help=f"git refs that hold card files (default: {', '.join(REFS)})")
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--order", action="store_true")
    args = ap.parse_args()
    all_cards = cards()
    done = built(args.ref or list(REFS), all_cards)
    wrong = problems(all_cards, done) if not args.ref else []
    if wrong:
        print("\n".join(wrong), file=sys.stderr)
        return 1
    todo = [(name, ps) for name, ps in needs() if name not in done]
    running = [name for name in RUNNING if name not in done]
    elsewhere = len(all_cards) - len(done) - len(running) - len(todo)
    other = f" + built on a branch not asked for {elsewhere}" if elsewhere else ""
    print(f"cards {len(all_cards)} = built {len(done)} + running {len(running)} + to build {len(todo)}{other}")
    for ref, n in Counter(done.values()).items():
        print(f"  built, first seen on {ref}: {n}")
    if args.check:
        return 0
    if args.order:
        sets = [ps for _, ps in todo]
        now = waiting(LANES, sets)
        print(f"\nthree lanes: a card waits {now:.2f} rounds in the mean")
        print_opened(rounds(LANES), sets)
        better = min(one_move(LANES), key=lambda lanes: waiting(lanes, sets))
        print(f"  best order one move away: {waiting(better, sets):.2f}, {' / '.join(map(' '.join, better))}")
        print("\none unit after the other, round by round:")
        at = rounds(LANES)
        print_opened({u: i for i, u in enumerate(sorted(at, key=lambda u: at[u]))}, sets)
        return 0
    at = rounds(LANES)
    groups = defaultdict(list)
    for name, ps in todo:
        groups[last(ps, at)].append((name, ps))
    of_mechanism = Counter({m: sum(len(g) for u, g in groups.items() if u[0] == m) for m in MECHANISMS})
    print("\n| 仕組み | 単位 | 枚数 | カードとランドスケープ |\n|---|---|---:|---|")
    for u in sorted(groups, key=lambda u: (list(MECHANISMS).index(u[0]), u)):
        names = []
        for name, ps in groups[u]:
            also = " ".join(sorted(ps - {u}))
            names.append(f"{name}（{also}）" if also else name)
        print(f"| {MECHANISMS[u[0]]} | {u} | {len(groups[u])} | {'、'.join(names)} |")
    print("\n" + "、".join(f"{m} {n}" for m, n in of_mechanism.items()) + f"、合計 {of_mechanism.total()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
