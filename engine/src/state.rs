//! The whole game as one `Copy` value.

use crate::cards::Impl;
use crate::decision::GameResult;
use crate::frame::Frame;
use crate::ids::{CardId, Cost, Player, Slot, Types};
use crate::turn::{ExtraTurns, Turn, When};
use crate::zones::{Loc, Zones};

/// Most card kinds one game can hold in its zones. Setup refuses a kingdom that needs more
/// (`SetupError::TooManyKinds`). Landscapes, Boons, Hexes and States do not count.
pub(crate) const MAX_KINDS: usize = 64;
/// Deepest stack of paused computations. Setup refuses a kingdom whose bound exceeds it
/// (`Kingdom::stack_bound`, design document F4).
pub(crate) const STACK_CAP: usize = 96;
/// Deferred effects alive at once (Durations, delayed triggers).
pub(crate) const PENDING_CAP: usize = 24;

/// One game. `Copy`, so `let b = a;` is the whole-state clone and it is a `memcpy`.
///
/// No field owns heap memory, enforced by the derive: a `Vec` or `Box` field is not `Copy`.
/// No field holds a random generator or a deck order: every random outcome is pulled from the
/// `Chance` passed to `step`, so a clone or a determinized state carries no hidden future.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub(crate) kinds: KindTable,
    /// Every card in the game and where it is. The only owner of card locations.
    pub(crate) zones: Zones,
    pub(crate) turn: Turn,
    pub(crate) extra: ExtraTurns,
    /// Effects that run later. Each holds the paused computation to resume and the in-play
    /// cards that stay in play while it waits.
    pub(crate) pending: Inline<PendingEffect, PENDING_CAP>,
    /// The paused position (ADR 0004). Frames hold no hidden card identity (design document F6).
    pub(crate) stack: Inline<Frame, STACK_CAP>,
    pub(crate) landscapes: Landscapes,
    pub(crate) fate: FateDecks,
    pub(crate) tokens: [Tokens; Player::COUNT],
    pub(crate) rules: Rules,
    pub(crate) result: Option<GameResult>,
}

/// Options that are part of a game's identity: a log stores them and replay uses them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    /// The engine takes a decision that has exactly one legal choice and does not return it.
    /// On by default. A decision with no legal choice is never returned either way.
    pub auto_single: bool,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules { auto_single: true }
    }
}

/// Whose card a kind is, for rules that differ by owner (Inheritance changes only the
/// owner's Estates, not the Supply's, Dominion-Adventures-Rules p.17).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Whose {
    /// In a player's possession: hand, deck, discard pile, in play, on a mat, set aside.
    Player(Player),
    /// Supply, trash, or a non-supply pile.
    Nobody,
}

impl State {
    pub(crate) fn id(&self, s: Slot) -> CardId {
        self.kinds.ids[s.0 as usize]
    }

    pub(crate) fn behavior(&self, s: Slot) -> Impl {
        self.kinds.impls[s.0 as usize]
    }

    /// Types right now of a card of kind `s` that belongs to `whose`. The one place that
    /// answers: printed types, then the owner's Inheritance, then an Overlord's chosen card.
    pub(crate) fn types_of(&self, s: Slot, whose: Whose) -> Types {
        todo!("info(id(s)).types, plus the inherited card's types when whose is the token owner and s is Estate: {s:?} {whose:?}")
    }

    /// Cost right now: printed cost, then Traits (Cheap), then reductions in effect this turn.
    pub(crate) fn cost_of(&self, s: Slot) -> Cost {
        todo!("{s:?}")
    }

    pub(crate) fn slot_of(&self, c: CardId) -> Option<Slot> {
        todo!("linear scan of kinds.ids[..len]: {c:?}")
    }

    pub(crate) fn whose(&self, at: Loc) -> Whose {
        at.owner().map_or(Whose::Nobody, Whose::Player)
    }
}

/// The card kinds in one game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct KindTable {
    pub(crate) len: u8,
    pub(crate) ids: [CardId; MAX_KINDS],
    /// Behavior per slot, resolved once at setup. Setup refuses a kingdom with an
    /// unimplemented card, so the engine never meets a kind without behavior.
    pub(crate) impls: [Impl; MAX_KINDS],
}

/// A set of in-play records, by index. `InPlay` has 64 records, so a `u64` holds any set.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct HostSet(pub(crate) u64);

/// A deferred effect: run `frame` for `player` at `when`. The cards in `hosts` stay in play
/// while it waits (a Duration, and through each card's `keeps`, whatever played it).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PendingEffect {
    pub(crate) player: Player,
    pub(crate) when: When,
    pub(crate) hosts: HostSet,
    pub(crate) frame: Frame,
}

/// Landscapes in this game (Events, Landmarks, Ways, Traits, ...) and their state. Named by
/// `CardId` and by their index here, never by `Slot`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Landscapes {
    pub(crate) ids: Inline<CardId, 6>,
    /// Way of the Mouse's set-aside card. The card itself is an identity record in the
    /// set-aside zone, seen by both players.
    pub(crate) mouse: Option<Slot>,
    /// Traits on kingdom piles, set at setup: (pile's kind, landscape index).
    pub(crate) traits: Inline<(Slot, u8), 2>,
}

/// Boons and Hexes are not cards (Dominion-Nocturne-Rules p.3), so they take no `Slot`.
/// Each deck holds one of each of 12, so a deck is a 12-bit set; drawing from it is a
/// chance event like drawing a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct FateDecks {
    pub(crate) boons: u16,
    pub(crate) boons_discard: u16,
    pub(crate) hexes: u16,
    pub(crate) hexes_discard: u16,
    /// Druid's three Boons, dealt face up at setup and out of the Boon deck for the game.
    pub(crate) druid: Option<[u8; 3]>,
}

/// Per-player counters that are not cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Tokens {
    pub(crate) vp: i16,
    /// Having any blocks buying cards and Events (Dominion-Empires-Rules p.4).
    pub(crate) debt: u8,
    /// States held, a bit each. States are not cards and take no `Slot`.
    pub(crate) states: u8,
    /// Boons kept until Clean-up, a bit per Boon.
    pub(crate) kept_boons: u16,
    /// Inheritance: the kind set aside under this player's Estate token.
    pub(crate) inherited: Option<Slot>,
    /// Once-per-game Events used, a bit per landscape index.
    pub(crate) events_used: u8,
    /// Turns taken that count for the tie-breaker: extra turns do not
    /// (Dominion2nd p.6, Dominion-Alchemy-Rules p.6).
    pub(crate) normal_turns: u16,
}

/// A vector with inline, fixed capacity. `Copy` when `T` is. Items past `len` are kept at
/// `T::default()` so that derived equality compares only live items.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Inline<T: Copy, const N: usize> {
    len: u8,
    items: [T; N],
}

impl<T: Copy + Default, const N: usize> Default for Inline<T, N> {
    fn default() -> Self {
        Inline { len: 0, items: [T::default(); N] }
    }
}

impl<T: Copy, const N: usize> Inline<T, N> {
    const FITS_U8: () = assert!(N <= u8::MAX as usize);

    pub(crate) fn len(&self) -> usize {
        self.len as usize
    }

    pub(crate) fn is_full(&self) -> bool {
        self.len() == N
    }

    pub(crate) fn as_slice(&self) -> &[T] {
        &self.items[..self.len()]
    }

    /// Callers check `is_full` or hold a bound that makes it impossible (design document F4).
    pub(crate) fn push(&mut self, x: T) {
        let () = Self::FITS_U8;
        assert!(!self.is_full(), "Inline capacity {N} exceeded: a bound in F4 is wrong");
        self.items[self.len()] = x;
        self.len += 1;
    }

    pub(crate) fn last(&self) -> Option<&T> {
        self.as_slice().last()
    }
}

impl<T: Copy + Default, const N: usize> Inline<T, N> {
    pub(crate) fn pop(&mut self) -> Option<T> {
        let i = self.len().checked_sub(1)?;
        self.len -= 1;
        Some(core::mem::take(&mut self.items[i]))
    }
}
