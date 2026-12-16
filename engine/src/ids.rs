//! Identifiers and the static card table.
//!
//! Two id spaces, on purpose:
//! - `CardId` is global: one per line of `data/cards/ids.txt` (cards, landscapes, Boons, Hexes,
//!   States). It crosses the public API and is the policy's action vocabulary. The index is
//!   append-only, so a number never changes meaning when cards are added.
//! - `Slot` is per game: the index of a card kind in `State::kinds`. Zones are arrays indexed by
//!   `Slot`. Only kinds that can sit in a zone take a slot; landscapes, Boons, Hexes and States
//!   are named by `CardId` and their own small indices, never by `Slot`.

/// One named thing in `data/cards`. Its number is its line in `data/cards/ids.txt`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CardId(pub(crate) u16);

impl CardId {
    pub fn name(self) -> &'static str {
        info(self).name
    }

    /// Parses an English card name, the `id` field of `data/cards`.
    pub fn by_name(name: &str) -> Option<CardId> {
        todo!("search INFO by name: {name}")
    }

    pub fn index(self) -> u16 {
        self.0
    }
}

/// A kind's index in one game's kind table. Never part of the public API.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub(crate) struct Slot(pub(crate) u8);

impl Slot {
    pub(crate) const FIRST: Slot = Slot(0);
}

/// Two players only (ADR 0001).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Player(pub(crate) u8);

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
/// never "up to" a cost without one (Dominion-Alchemy-Rules p.2). The same componentwise
/// reading for Debt is an assumption (Q-0008).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cost {
    pub coins: u8,
    pub potion: bool,
    pub debt: u8,
}

impl Cost {
    pub fn le(self, other: Cost) -> bool {
        todo!("coins <= coins && (!potion || other.potion) && debt <= debt: {other:?}")
    }

    /// "Costs less than": up to and not equal. Assumption (Q-0008).
    pub fn lt(self, other: Cost) -> bool {
        self.le(other) && self != other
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

pub(crate) fn info(id: CardId) -> &'static Info {
    &INFO[id.0 as usize]
}

include!(concat!(env!("OUT_DIR"), "/card_table.rs"));
