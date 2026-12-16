//! The whole game as one `Copy` value, and the reads card code may make of it.

use crate::cards::Impl;
use crate::decision::GameResult;
use crate::frame::Frame;
use crate::ids::{CardId, Cost, Player, Slot, StateCard, Types};
use crate::turn::{ExtraTurns, Flag, Phase, Source, Turn, When};
use crate::zones::{Loc, PlayRef, Zones};

/// Most card kinds one game can hold in its zones. Setup refuses a kingdom that needs more
/// (`SetupError::TooManyKinds`). Landscapes, Boons, Hexes and States do not count. 63, not 64:
/// a deck `Cell` keeps the kind in 6 bits, and the value of slot 63 seen by both players is its
/// unknown marker (`zones::Cell`).
pub(crate) const MAX_KINDS: usize = 63;
/// Deepest stack of paused computations. `Steps::flush` checks it at run time. The setup
/// bound (`Kingdom::stack_bound`) is the kernel unit's work: derived from the real frames and
/// measured, not settled here (design document, capacity table).
pub(crate) const STACK_CAP: usize = 96;
/// Distinct pending effects alive at once. Identical ones merge into one entry with a count,
/// so the bound is the number of distinct (player, timing, frame) values. The setup bound
/// (`Kingdom::pending_bound`) is the kernel unit's work.
pub(crate) const PENDING_CAP: usize = 24;

pub(crate) type Stack = Inline<Frame, STACK_CAP>;

/// One game. `Copy`, so `let b = a;` is the whole-state clone and it is a `memcpy`.
///
/// No field owns heap memory, enforced by the derive: a `Vec` or `Box` field is not `Copy`.
/// No field holds a random generator or a deck order: every random outcome is pulled from the
/// `Chance` passed to `step`, so a clone or a determinized state carries no hidden future.
///
/// The fields are hidden from `cards/` (B6); card code reads through the methods below.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct State {
    pub(in crate::kernel) kinds: KindTable,
    /// Every card in the game and where it is. The only owner of card locations.
    pub(in crate::kernel) zones: Zones,
    pub(in crate::kernel) turn: Turn,
    pub(in crate::kernel) extra: ExtraTurns,
    /// Effects that run later. Each holds the paused computation to resume and the in-play
    /// cards that stay in play while it waits.
    pub(in crate::kernel) pending: Pending,
    /// The paused position (ADR 0004). Frames hold no hidden card identity at a decision of the
    /// other player (design document F6).
    pub(in crate::kernel) stack: Stack,
    pub(in crate::kernel) landscapes: Landscapes,
    pub(in crate::kernel) fate: FateDecks,
    pub(in crate::kernel) tokens: [Tokens; Player::COUNT],
    pub(in crate::kernel) rules: Rules,
    pub(in crate::kernel) result: Option<GameResult>,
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

/// Reads for card code. Each answers from the true state; what a player may know is the
/// business of `observe`, and a card asks only on behalf of the player whose effect it runs.
impl State {
    pub(crate) fn id(&self, s: Slot) -> CardId {
        self.kinds.ids[s.index()]
    }

    /// The printed kind's behavior. For a card in a player's possession use `behavior_of`.
    pub(crate) fn behavior(&self, s: Slot) -> Impl {
        self.kinds.impls[s.index()]
    }

    /// Behavior right now of a card of kind `s` that belongs to `whose`: the printed kind's,
    /// except that the token owner's Estates follow the inherited card (Dominion-Adventures-Rules
    /// p.17). The one place that answers for playing a card, for listing it in a trigger window,
    /// and for the Duration test, as `types_of` is for types.
    pub(crate) fn behavior_of(&self, s: Slot, whose: Whose) -> Impl {
        todo!("tokens[p].inherited when whose is Player(p) and s is Estate, else behavior(s): {s:?} {whose:?}")
    }

    /// The slot of a kind in this game, if it is in the game.
    pub(crate) fn slot_of(&self, c: CardId) -> Option<Slot> {
        todo!("linear scan of kinds.ids[..len]: {c:?}")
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

    pub(crate) fn whose(&self, at: Loc) -> Whose {
        at.owner().map_or(Whose::Nobody, Whose::Player)
    }

    /// Whether some kind present in `at` passes `f` (Bureaucrat: a Victory card in hand).
    pub(crate) fn any(&self, at: Loc, f: &dyn Fn(Slot) -> bool) -> bool {
        todo!("zones.kinds_in(at, ..) until f holds: {at:?}")
    }

    pub(crate) fn count(&self, at: Loc, card: Slot) -> u8 {
        self.zones.count(at, card)
    }

    pub(crate) fn size(&self, at: Loc) -> u16 {
        self.zones.size(at)
    }

    /// The `i`-th card from the top of `p`'s deck when `p` knows it (after a look or a reveal).
    pub(crate) fn known_top(&self, p: Player, i: u8) -> Option<Slot> {
        self.zones.known_top(p, i)
    }

    /// Every card `p` has, wherever it is: hand, deck, discard pile, in play, Tavern mat, set
    /// aside with an owner, Inheritance's card. For end-of-game counts (Gardens).
    pub(crate) fn owned(&self, p: Player) -> u16 {
        todo!("sum of zones.size over p's locations plus kept_aside records owned by p: {p:?}")
    }

    /// Empty Supply piles. A pile counts once however many kinds it holds; kinds outside the
    /// Supply (Cursed Gold, the Mouse's card) are not piles (Poacher, Dominion2nd p.13).
    pub(crate) fn empty_supply_piles(&self) -> u8 {
        todo!("zones.supply piles with in_supply and no cards")
    }

    pub(crate) fn phase(&self) -> Phase {
        self.turn.phase
    }

    pub(crate) fn turn_has(&self, f: Flag) -> bool {
        self.turn.has(f)
    }

    /// Whether the turn before this one was taken by the same player (Outpost).
    pub(crate) fn previous_turn_was_mine(&self) -> bool {
        self.turn.previous_was_mine
    }

    /// Plays of kind `card` this turn so far, the current play included.
    pub(crate) fn played_this_turn(&self, card: Slot) -> u8 {
        self.turn.played.get(card)
    }

    /// The kind an in-play card is acting as (Overlord), if any.
    pub(crate) fn acting_as(&self, r: PlayRef) -> Option<Slot> {
        todo!("{r:?}")
    }

    pub(crate) fn landscape_id(&self, i: u8) -> CardId {
        self.landscapes.ids.as_slice()[i as usize]
    }

    /// The card number that names `src` in a decision. A pending effect is named by the card
    /// whose code registered it: a kind, a Boon, a landscape or a State (B2).
    pub(crate) fn source_id(&self, src: Source) -> CardId {
        match src {
            Source::Card(c) => self.id(c),
            Source::Pending(i) => self.pending.card_id(i),
            Source::Landscape(i) => self.landscape_id(i),
            Source::State(st) => st.card(),
        }
    }

    pub(crate) fn holds_state(&self, p: Player, st: StateCard) -> bool {
        self.tokens[p.index()].states & st.bit() != 0
    }

    /// Cards picked so far by `p`'s set pick in progress.
    pub(crate) fn selected_count(&self, p: Player) -> u8 {
        todo!("zones.selected(p).total(): {p:?}")
    }
}

/// The card kinds in one game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct KindTable {
    pub(in crate::kernel) len: u8,
    pub(in crate::kernel) ids: [CardId; MAX_KINDS],
    /// Behavior per slot, resolved once at setup. Setup refuses a kingdom with an
    /// unimplemented card, so the engine never meets a kind without behavior.
    pub(in crate::kernel) impls: [Impl; MAX_KINDS],
}

impl KindTable {
    /// The kinds in slot order. `None` for no kind, more than `MAX_KINDS`, or a card without a
    /// card file. Slots past `len` repeat the first kind, so equal kind lists give equal tables.
    pub(in crate::kernel) fn new(ids: &[CardId]) -> Option<KindTable> {
        let first = *ids.first()?;
        if ids.len() > MAX_KINDS {
            return None;
        }
        let mut t = KindTable { len: ids.len() as u8, ids: [first; MAX_KINDS], impls: [Impl::of(first)?; MAX_KINDS] };
        for (i, &id) in ids.iter().enumerate() {
            t.ids[i] = id;
            t.impls[i] = Impl::of(id)?;
        }
        Some(t)
    }

    pub(in crate::kernel) fn id_of(&self, s: Slot) -> CardId {
        self.ids[s.index()]
    }
}

/// A set of in-play records, by index. `InPlay` has 64 records, so 64 bits hold any set. Kept as
/// bytes, not a `u64`, so that it adds no alignment to `Played` and `PendingEffect`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct HostSet(pub(in crate::kernel) [u8; 8]);

impl HostSet {
    pub(in crate::kernel) const EMPTY: HostSet = HostSet([0; 8]);

    pub(crate) fn of(r: Option<PlayRef>) -> HostSet {
        HostSet(r.map_or(0u64, |r| 1 << r.ix()).to_le_bytes())
    }

    pub(in crate::kernel) fn bits(self) -> u64 {
        u64::from_le_bytes(self.0)
    }

    pub(in crate::kernel) fn from_bits(bits: u64) -> HostSet {
        HostSet(bits.to_le_bytes())
    }
}

/// A later effect: run `frame` for `player` at `when`, `count` times. The cards in `hosts` stay
/// in play while it waits (a Duration, and through each card's `keeps`, whatever played it).
/// `next_turn`: a Duration's half that waits for its owner's next turn; otherwise it lasts until
/// the end of this turn, after the `TurnEnd` window.
///
/// `frame: None` is an entry that only keeps its hosts in play (Outpost). It is never offered
/// in a window, and the start of its player's next turn uses it up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PendingEffect {
    pub(crate) player: Player,
    pub(crate) when: When,
    pub(crate) next_turn: bool,
    /// Copies merged into this entry. A `u16` sits in the padding before `hosts`, and plays of
    /// one kind in one turn stay far below its limit.
    pub(crate) count: u16,
    pub(crate) hosts: HostSet,
    pub(crate) frame: Option<Frame>,
}

/// The pending effects. Two registrations with the same player, timing, lifetime and frame are
/// one entry: their hosts are united and the count goes up. They run in the same window and
/// release their hosts at the same Clean-up, so nothing is lost by merging (B4). In a window an
/// entry is named by its index (`Source::Pending`), shown as the card that registered it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Pending(Inline<PendingEffect, PENDING_CAP>);

impl Pending {
    pub(crate) fn add(
        &mut self,
        player: Player,
        when: When,
        next_turn: bool,
        host: Option<PlayRef>,
        frame: Option<Frame>,
    ) {
        todo!("merge into the entry with equal (player, when, next_turn, frame): hosts |= HostSet::of(host), count += 1; else push: {player:?} {when:?} {next_turn} {host:?} {frame:?}")
    }

    pub(crate) fn hosts(&self) -> HostSet {
        todo!()
    }

    /// The card that registered entry `i`.
    pub(crate) fn card_id(&self, i: u8) -> CardId {
        todo!("the CardFrame's card_id of entry {i}")
    }
}

/// Landscapes in this game (Events, Landmarks, Ways, Traits, ...) and their state. Named by
/// `CardId` and by their index here, never by `Slot`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Landscapes {
    pub(crate) ids: Inline<CardId, 6>,
    /// Way of the Mouse's set-aside card. The card itself is an identity record in the
    /// set-aside zone, seen by both players.
    pub(crate) mouse: Option<Slot>,
    /// Traits on kingdom piles, set at setup: (pile's kind, landscape index). Setup refuses a
    /// kingdom with more (`SetupError::Capacity`).
    pub(crate) traits: Inline<(Slot, u8), 2>,
}

/// Boons and Hexes are not cards (Dominion-Nocturne-Rules p.3), so they take no `Slot`.
/// Each deck holds one of each of 12, so a deck is a 12-bit set of `Boon` or `Hex` indices;
/// drawing from it is a chance event like drawing a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct FateDecks {
    pub(crate) boons: u16,
    pub(crate) boons_discard: u16,
    pub(crate) hexes: u16,
    pub(crate) hexes_discard: u16,
    /// Druid's three Boons, dealt face up at setup and out of the Boon deck for the game.
    pub(crate) druid: Option<[crate::ids::Boon; 3]>,
}

/// Per-player counters that are not cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Tokens {
    pub(crate) vp: i16,
    /// Having any blocks buying cards and Events (Dominion-Empires-Rules p.4).
    pub(crate) debt: u8,
    /// States held, a bit per `StateCard`.
    pub(crate) states: u8,
    /// Boons kept until Clean-up (`Behavior::KEEP_UNTIL_CLEANUP`), a bit per Boon. Clean-up
    /// returns them to the Boon discard pile.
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

    /// Callers hold a bound that makes a full list impossible: each use names its row in the
    /// design document's capacity table. The assertion is the last line of defence.
    pub(crate) fn push(&mut self, x: T) {
        let () = Self::FITS_U8;
        assert!(!self.is_full(), "Inline capacity {N} exceeded: a bound in the capacity table is wrong");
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
