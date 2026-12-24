//! Identifiers and the static card table.
//!
//! Two id spaces, on purpose:
//! - `CardId` is global: one per line of `data/cards/ids.txt` (cards, landscapes, Boons, Hexes,
//!   States). It crosses the public API and is the policy's action vocabulary. The index is
//!   append-only, so a number never changes meaning when cards are added.
//! - `Slot` is per game: the index of a card kind in `State::kinds`. Zones are arrays indexed by
//!   `Slot`. Only kinds that can sit in a zone take a slot; landscapes, Boons, Hexes and States
//!   are named by `CardId` and their own small indices (`Boon`, `Hex`, `StateCard`), never by
//!   `Slot`.

use crate::state::MAX_KINDS;

/// One named thing in `data/cards`. Its number is its line in `data/cards/ids.txt`.
///
/// Only the engine makes one (the generated table, the decoding of a `Choice`): the field is
/// hidden from `cards/`, so card code names a card by its `id::NAME` constant.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CardId(pub(in crate::kernel) u16);

impl CardId {
    pub fn name(self) -> &'static str {
        info(self).name
    }

    /// Parses an English card name, the `id` field of `data/cards`. A retired number is not a
    /// card any more, so its name does not parse.
    pub fn by_name(name: &str) -> Option<CardId> {
        number_in(&INFO, name)
    }

    pub const fn index(self) -> u16 {
        self.0
    }
}

/// A kind's index in one game's kind table. Never part of the public API.
///
/// Only the engine makes one (setup, the zone walks, the decoding of a `Choice`): the field is
/// private to this file, and there is no `Default`, so card code gets a `Slot` from a decision,
/// a trigger, or `State::slot_of`, never by numbering kinds itself (B6).
///
/// Every `Slot` is below `MAX_KINDS`: `new` refuses the rest. So every array indexed by a slot
/// has room for it, and no deck `Cell` can encode the unknown marker (`zones::Cell`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Slot(u8);

impl Slot {
    pub(in crate::kernel) const FIRST: Slot = Slot(0);

    /// `None` at or above `MAX_KINDS`.
    pub(in crate::kernel) const fn new(i: usize) -> Option<Slot> {
        if i < MAX_KINDS {
            Some(Slot(i as u8))
        } else {
            None
        }
    }

    /// Every slot a game can have, ascending.
    pub(in crate::kernel) fn all() -> impl Iterator<Item = Slot> {
        (0..MAX_KINDS as u8).map(Slot)
    }

    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

/// Two players only (ADR 0001). Card code takes a `Player` from `Me`, a frame or `Fired`, or names
/// `P0` and `P1`; the field is hidden from `cards/`, so no value outside `0..COUNT` can be built
/// there. `Default` is `P0`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Player(pub(in crate::kernel) u8);

impl Player {
    pub const COUNT: usize = 2;
    pub const P0: Player = Player(0);
    pub const P1: Player = Player(1);

    pub const fn other(self) -> Player {
        Player(1 - self.0)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// A cost. "Up to X" holds when every component is at most X's, so a cost with a Potion is
/// never "up to" a cost without one (Dominion-Alchemy-Rules p.2), and Debt compares on its own
/// the same way, a missing part counting as 0 (Dominion-Empires-Rules p.4, Q-0008).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cost {
    pub coins: u8,
    pub potion: bool,
    pub debt: u8,
}

impl Cost {
    pub fn le(self, other: Cost) -> bool {
        self.coins <= other.coins && (!self.potion || other.potion) && self.debt <= other.debt
    }

    /// "Costs less than": up to and not equal (Dominion-Empires-Rules p.4, Q-0008).
    pub fn lt(self, other: Cost) -> bool {
        self.le(other) && self != other
    }

    /// `self` with `n` more coins: the cap of "costing up to N more than" (Remodel, Mine).
    pub(crate) fn plus(self, n: u8) -> Cost {
        Cost { coins: self.coins.saturating_add(n), ..self }
    }

    pub(crate) const fn coins(n: u8) -> Cost {
        Cost { coins: n, potion: false, debt: 0 }
    }
}

/// Card types as a bit set. The constants are generated from the types in `data/cards`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Types(pub(crate) u64);

impl Types {
    pub const fn has(self, t: Types) -> bool {
        self.0 & t.0 != 0
    }

    pub const fn with(self, t: Types) -> Types {
        Types(self.0 | t.0)
    }

    /// The lowest type in the set, as a bit index (64 for none), so a step can carry one type
    /// in a byte.
    pub(crate) const fn lowest(self) -> u8 {
        self.0.trailing_zeros() as u8
    }

    /// The highest type in a set that is not empty, as a bit index.
    pub(crate) const fn highest(self) -> u8 {
        63 - self.0.leading_zeros() as u8
    }
}

/// The `kind` column of `data/cards`, plus `Retired` for a number whose card left the database.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Class {
    Kingdom,
    BasicSupply,
    SpecialSupply,
    NonSupply,
    Landscape,
    Component,
    Retired,
}

/// Facts from `data/cards`. No effects: those are code in `cards/`.
pub(crate) struct Info {
    pub(crate) name: &'static str,
    pub(crate) class: Class,
    pub(crate) types: Types,
    pub(crate) cost: Option<Cost>,
}

/// The number of the line of `table` named `name`, skipping retired numbers: a card that comes
/// back after its number was retired has a new number.
fn number_in(table: &[Info], name: &str) -> Option<CardId> {
    let i = table.iter().position(|info| info.name == name && info.class != Class::Retired)?;
    // INFO has CARD_COUNT entries, and CARD_COUNT fits a u16 (the action space is 792).
    u16::try_from(i).ok().map(CardId)
}

pub(crate) fn info(id: CardId) -> &'static Info {
    // In range: a `CardId` comes from the generated `id` constants and tables, or from
    // `Choice::from_index`, which checks `CARD_COUNT`; card code cannot build one.
    &INFO[id.0 as usize]
}

/// A Boon by its index in `BOONS` (generated: the cards of type Boon in `CardId` order). Boons
/// are not cards (Dominion-Nocturne-Rules p.3), so they take no `Slot`; a Boon deck is a 12-bit
/// set of these indices. No `Default`: card code gets a `Boon` from a decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Boon(pub(in crate::kernel) u8);

/// A Hex by its index in `HEXES`, as `Boon` is for Boons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hex(pub(in crate::kernel) u8);

// In range: a `Boon` or `Hex` index names a bit of a 12-bit fate deck (`Chance::fate`), and card
// code cannot build one.
macro_rules! fate_card {
    ($T:ident, $table:ident, $deck:ident) => {
        impl $T {
            /// Every one, as a deck.
            pub(in crate::kernel) const ALL: u16 = (1 << $table.len()) - 1;

            pub(crate) fn id(self) -> CardId {
                $table[self.0 as usize]
            }

            /// The one that is the card `c`.
            #[cfg(test)]
            pub(crate) fn of(c: CardId) -> $T {
                $T($table.iter().position(|&b| b == c).expect("a card of this deck") as u8)
            }

            /// This one in a deck.
            pub(crate) const fn bit(self) -> u16 {
                1 << self.0
            }

            /// Takes one, drawn by `chance`, out of `deck`, which is not empty.
            pub(in crate::kernel) fn take(deck: &mut u16, chance: &mut dyn crate::chance::Chance) -> $T {
                let it = $T(chance.fate(crate::chance::FateDeck::$deck, *deck));
                assert!(*deck & it.bit() != 0, "a card of the deck");
                *deck &= !it.bit();
                it
            }
        }
    };
}
fate_card!(Boon, BOONS, Boons);
fate_card!(Hex, HEXES, Hexes);

/// A State a player can hold. States are not cards and take no `Slot`. A two-sided State card
/// in `data/cards` gives two values here, its sides; `card` names the `data/cards` entry, and a
/// player holds at most one side of each card (Dominion-Nocturne-Rules p.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StateCard {
    Deluded,
    Envious,
    Miserable,
    TwiceMiserable,
    LostInTheWoods,
}

impl StateCard {
    /// Every side of every State card.
    pub(crate) const ALL: [StateCard; 5] = [
        StateCard::Deluded,
        StateCard::Envious,
        StateCard::Miserable,
        StateCard::TwiceMiserable,
        StateCard::LostInTheWoods,
    ];

    pub(crate) const fn bit(self) -> u8 {
        1 << self as u8
    }

    pub(crate) fn card(self) -> CardId {
        match self {
            StateCard::Deluded | StateCard::Envious => id::ENVIOUS_DELUDED,
            StateCard::Miserable | StateCard::TwiceMiserable => id::MISERABLE_TWICE_MISERABLE,
            StateCard::LostInTheWoods => id::LOST_IN_THE_WOODS,
        }
    }

    /// Both sides of this side's card, as bits: taking one side returns the other (Misery turns
    /// Miserable into Twice Miserable).
    pub(crate) const fn card_bits(self) -> u8 {
        match self {
            StateCard::Deluded | StateCard::Envious => StateCard::Deluded.bit() | StateCard::Envious.bit(),
            StateCard::Miserable | StateCard::TwiceMiserable => {
                StateCard::Miserable.bit() | StateCard::TwiceMiserable.bit()
            }
            StateCard::LostInTheWoods => StateCard::LostInTheWoods.bit(),
        }
    }
}

/// An Artifact: at most one player holds it, and it is no card and takes no `Slot`
/// (Dominion-Renaissance-Rules p.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Artifact {
    Flag,
    Horn,
    Key,
    Lantern,
    TreasureChest,
}

impl Artifact {
    pub(crate) const COUNT: usize = 5;

    pub(crate) const ALL: [Artifact; Artifact::COUNT] =
        [Artifact::Flag, Artifact::Horn, Artifact::Key, Artifact::Lantern, Artifact::TreasureChest];

    pub fn card(self) -> CardId {
        match self {
            Artifact::Flag => id::FLAG,
            Artifact::Horn => id::HORN,
            Artifact::Key => id::KEY,
            Artifact::Lantern => id::LANTERN,
            Artifact::TreasureChest => id::TREASURE_CHEST,
        }
    }
}

/// What a player holds beside cards, and what a trigger is live through (`Live::Held`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Held {
    State(StateCard),
    Artifact(Artifact),
}

impl Held {
    pub(crate) fn card(self) -> CardId {
        match self {
            Held::State(st) => st.card(),
            Held::Artifact(a) => a.card(),
        }
    }
}

#[expect(
    dead_code,
    reason = "the generated card table holds one id constant per card in data/cards/ids.txt, and most of them are named by no card file or test yet; remove this attribute when every generated constant is used"
)]
mod table {
    use super::*;
    include!(concat!(env!("OUT_DIR"), "/card_table.rs"));
}
pub use table::CARD_COUNT;
pub(crate) use table::{id, BOONS, HEXES, INFO};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::KindTable;

    fn cost(coins: u8, potion: bool, debt: u8) -> Cost {
        Cost { coins, potion, debt }
    }

    /// "Up to" holds when every component is at most the other's (Dominion-Alchemy-Rules p.2,
    /// Dominion-Empires-Rules p.4). Each component in each direction.
    #[test]
    fn a_cost_is_up_to_another_when_each_component_is() {
        let cases = [
            (cost(3, false, 0), cost(4, false, 0), true, "fewer coins"),
            (cost(4, false, 0), cost(3, false, 0), false, "more coins"),
            (cost(4, false, 0), cost(4, false, 0), true, "equal"),
            (cost(2, true, 0), cost(5, false, 0), false, "a Potion is never up to no Potion"),
            (cost(2, false, 0), cost(2, true, 0), true, "no Potion is up to a Potion"),
            (cost(2, true, 0), cost(2, true, 0), true, "a Potion and a Potion"),
            (cost(3, true, 0), cost(2, true, 0), false, "more coins with a Potion each"),
            (cost(0, false, 4), cost(0, false, 8), true, "less Debt"),
            (cost(0, false, 8), cost(0, false, 4), false, "more Debt"),
            (cost(4, false, 0), cost(4, false, 2), true, "no Debt is up to Debt"),
            (cost(4, false, 2), cost(4, false, 0), false, "Debt is not up to no Debt"),
        ];
        for (a, b, le, why) in cases {
            assert_eq!(a.le(b), le, "{a:?} up to {b:?}: {why}");
            assert_eq!(a.lt(b), le && a != b, "{a:?} less than {b:?}: {why}");
        }
        assert_eq!(cost(3, false, 0).plus(2), cost(5, false, 0));
        assert_eq!(cost(254, true, 1).plus(9), cost(255, true, 1), "coins stop at 255");
    }

    /// Lookup by name: every card in the table round-trips, names are exact, and a retired
    /// number does not answer, even when a card of the same name came back under a new one.
    #[test]
    fn a_name_finds_its_number_and_never_a_retired_one() {
        for (i, entry) in INFO.iter().enumerate() {
            if entry.class != Class::Retired {
                assert_eq!(CardId::by_name(entry.name).map(CardId::index), Some(i as u16), "{}", entry.name);
            }
        }
        assert_eq!(CardId::by_name("Copper"), Some(id::COPPER));
        assert_eq!(CardId::by_name("copper"), None, "exact case");
        assert_eq!(CardId::by_name("No Such Card"), None);
        let line = |name: &'static str, class: Class| Info { name, class, types: Types(0), cost: None };
        let table = [line("Old", Class::Retired), line("Kept", Class::Kingdom), line("Old", Class::Kingdom)];
        assert_eq!(number_in(&table, "Old"), Some(CardId(2)), "the new number, not the retired one");
        assert_eq!(number_in(&table, "Kept"), Some(CardId(1)));
        assert_eq!(number_in(&table[..1], "Old"), None, "only a retired number");
    }

    /// The public `CardId::by_name` keeps the retired-number rule whatever `data/cards` holds:
    /// for the name of every line, retired or not, it answers a line of that name that is not
    /// retired, and answers one exactly when such a line exists.
    #[test]
    fn by_name_never_answers_a_retired_number_whatever_the_data() {
        for entry in INFO.iter() {
            let live = INFO.iter().any(|e| e.name == entry.name && e.class != Class::Retired);
            match CardId::by_name(entry.name) {
                Some(c) => {
                    let found = &INFO[c.index() as usize];
                    assert!(found.name == entry.name && found.class != Class::Retired, "{}", entry.name);
                }
                None => assert!(!live, "{} has a live line", entry.name),
            }
        }
    }

    /// The kind table holds up to `MAX_KINDS` kinds and refuses more, and refuses none.
    #[test]
    fn the_kind_table_refuses_more_kinds_than_the_limit() {
        assert!(KindTable::new(&[id::COPPER; MAX_KINDS]).is_some(), "{MAX_KINDS} kinds");
        assert!(KindTable::new(&[id::COPPER; MAX_KINDS + 1]).is_none(), "{} kinds", MAX_KINDS + 1);
        assert!(KindTable::new(&[]).is_none(), "no kind");
        let t = KindTable::new(&[id::COPPER, id::GOLD]).expect("two kinds");
        assert_eq!(Slot::all().take(2).map(|s| t.id_of(s)).collect::<Vec<_>>(), [id::COPPER, id::GOLD]);
    }
}
