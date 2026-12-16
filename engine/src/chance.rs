//! The source of every random outcome.
//!
//! The engine never shuffles. A deck's unknown part is a multiset, and its order is decided one
//! card at a time, when a card is drawn or looked at. Each such moment asks the caller's
//! `Chance` for one card. Drawing uniformly from the remaining multiset at each draw gives the
//! same distribution as shuffling first and drawing in order, as long as nobody saw the order
//! in between, which is exactly when the pool is used.
//!
//! Three sources plug in without the engine knowing which:
//! - `Rng`: a seeded generator. A seed and the list of choices replay the same game.
//! - `log::Script`: answers from a recorded game, in log order. Human logs record the order of
//!   drawn cards, which is this interface's unit.
//! - A searcher's own `Rng` after `Observation::determinize`, so search never reads the real
//!   game's future: the real game has none stored.

use crate::ids::{CardId, Player, Slot};
use crate::state::KindTable;
use crate::zones::Counts;

pub trait Chance {
    /// Picks the next card out of a set whose order nobody knows.
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick;

    /// Picks the next Boon or Hex out of `remaining`, a set of indices 0..12.
    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8;
}

/// One draw from an unknown set: whose deck, and how many of each kind remain.
pub struct DrawEvent<'a> {
    pub(in crate::kernel) player: Player,
    pub(in crate::kernel) kinds: &'a KindTable,
    pub(in crate::kernel) pool: &'a Counts,
}

/// An answer to a `DrawEvent`: one of its kinds. Opaque so that a source cannot name a kind
/// the pool lacks; `DrawEvent` hands them out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DrawPick(pub(in crate::kernel) Slot);

impl DrawEvent<'_> {
    pub fn player(&self) -> Player {
        self.player
    }

    /// Cards left in the set.
    pub fn total(&self) -> u16 {
        self.pool.total()
    }

    /// The kind at position `r` when the set is laid out by kind, `r < total()`. A uniform `r`
    /// gives a uniform card.
    pub fn nth(&self, r: u16) -> DrawPick {
        todo!("walk kinds in slot order, subtracting counts: {r}")
    }

    /// The pick for a named card, if the set holds one. Used by `Script`.
    pub fn find(&self, card: CardId) -> Option<DrawPick> {
        todo!("{card:?}")
    }

    /// Kinds with their counts, for a searcher that enumerates chance outcomes.
    pub fn each(&self, f: &mut dyn FnMut(CardId, u8, DrawPick)) {
        todo!()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FateDeck {
    Boons,
    Hexes,
}

/// A small seeded generator (wyrand family). 8 bytes, `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rng {
    s: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng { s: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        todo!()
    }

    /// Uniform in `0..n` (multiply-shift, no modulo bias worth measuring at these sizes).
    pub fn below(&mut self, n: u32) -> u32 {
        todo!("{n}")
    }
}

impl Chance for Rng {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        let r = self.below(ev.total() as u32) as u16;
        ev.nth(r)
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        todo!("uniform over the set bits of `remaining`: {deck:?} {remaining:#x}")
    }
}
