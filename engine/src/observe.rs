//! What one player may know, and building a full state back from it.
//!
//! Knowledge is tracked in the zones as seen marks, by the one function that moves cards
//! (`Zones::apply`). An observation is its own type (F5): no engine function accepts it in place
//! of a `State`, and the only way back to a `State` is `determinize`.
//!
//! What the viewer knows (design document, "観測、サンプリング、ログ（観測の単位）", the table):
//! - Public zones in full: the Supply (Dominion2nd p.3), the trash, every card in play, the
//!   face-up set-aside groups and records, the Tavern and Island mats, the cards a
//!   possessed turn set aside (`Zone::PossessedTrash`),
//!   and the top of each discard pile (Dominion2nd p.8, p.9). So are the turn, its counters,
//!   tokens, States, the pending effects, the extra turns queued, the landscapes, the Boon and Hex
//!   piles, and the result: every event that changes them is public.
//! - Every size. Dominion2nd p.9 lets a player count the own deck only, but
//!   each size follows from public counts of the moves, so a player who remembers knows it.
//!   Assumption (Q-0012).
//! - The viewer's own hand, discard pile and deck contents in full: each card the viewer owns
//!   arrived where the viewer saw it, or as a multiset the viewer already knew (a shuffle, a whole
//!   deck put into the discard pile). An assumption of perfect recall (Q-0012).
//! - Of every deck, the positions the viewer has seen, and for each position who has seen it:
//!   that a player looked is public, what they saw is not. A position fixed by a shuffle and seen
//!   by nobody is unknown to both players; for the viewer's own deck the multiset of such
//!   positions is known (`own_unseen`).
//! - Of the other player's hand and discard pile, the cards the seen marks prove, which are a
//!   lower bound of what the viewer can prove (`Zones`), and how many more there are.
//! - Of the other player's Native Village mat and the cards set aside face down, those that wait
//!   (Haven) and those no effect brings back, how many there are and the ones the viewer has seen: before they went there, or in
//!   a turn the viewer controlled (Q-0062). The viewer's own in full.
//! - In a turn the viewer controls (Possession), the possessed player's hand: the possessor sees
//!   that player's cards for the whole turn (Dominion-Alchemy-Rules p.5).
//! - The paused position: the decision (actor, subject, kind) for both players, an assumption
//!   (Q-0012), and the legal choices for its actor only. The frame stack and the pending effects
//!   are copied with every field a frame declares hidden from the viewer (`frame::Holds`)
//!   replaced: the card Library just drew is known to its owner alone (Dominion2nd p.13, p.9).
//!   `determinize` deals that field a hidden card of the owner's hand with the declared types.
//!   A field declared as one no game reaches at a decision is counted (`unreached`), not hidden.

use crate::answers::EFFECT_MODES;
use crate::chance::{Chance, DrawEvent, DrawKind};
use crate::decision::{Decision, GameResult, Legal};
use crate::frame::{Frame, Hidden, Holds};
use crate::ids::{Artifact, CardId, Player, Slot, StateCard, Types, HEXES};
use crate::state::{Heir, State, MAX_KINDS};
use crate::turn::{EngineFrame, Flag, Phase, TurnKind, When};
use crate::zones::{mix, Cell, Counts, Deck, Group, Loc, PlayRef, Relabel, Seen, Waiting, Zones, IN_PLAY_CAP};

/// The kind a masked deck position shows when the viewer has not seen it. The position keeps
/// who has seen it, and `observe` reads such positions by their seen bits, never by this kind.
const HIDDEN: Slot = Slot::FIRST;

/// The positions from the top of a deck that `Observation::deck_shown` answers for: what an `i16`
/// holds as bits. The deepest card one player has seen lay 6 from the top in 2.9 million decisions
/// of random games of every accepted card, and 4 from the top in 2.0 million of the base set.
pub const SHOWN_DEPTH: usize = 15;

/// One player's view. `Copy`, fixed size, no heap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Observation {
    viewer: Player,
    /// The state with what the viewer may not know taken out. The other player's hand and
    /// discard pile hold only the cards the marks prove, and their selection is cleared (unless
    /// the viewer controls their turn); every deck position the viewer has not seen shows
    /// `HIDDEN` with its seen bits; the other player's deck has no pool. Private, so that it
    /// cannot be handed to `step`.
    masked: State,
    /// The other player's cards whose place among their hand, discard pile, Native Village mat,
    /// cards that wait set aside and deck positions the viewer cannot tell apart: the hand,
    /// discard pile and mat less the marks, the waiting cards and deck positions the viewer has
    /// not seen, and the unknown part of their deck.
    unknown: Counts,
    /// How many of `unknown` sit in the other player's hand, discard pile, Native Village mat and among
    /// the cards nothing brings back.
    hidden_hand: u16,
    hidden_discard: u16,
    hidden_village: u16,
    hidden_stranded: u16,
    /// The kinds of the viewer's own deck positions that the viewer has not seen.
    own_unseen: Counts,
    /// Frame fields the viewer may not know that the observation left in place: each is in a
    /// frame declared as one no game of the cards setup accepts holds at a decision.
    unreached: u8,
}

/// A zone, as an observation names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Hand(Player),
    Deck(Player),
    Discard(Player),
    InPlay(Player),
    Tavern(Player),
    /// Public.
    IslandMat(Player),
    /// Face down: the other player sees how many cards it holds.
    VillageMat(Player),
    /// The cards set aside face down that no effect brings back, seen as the Native Village mat is.
    Stranded(Player),
    /// The cards the player's waiting effects set aside face down (Haven).
    Waiting(Player),
    /// The face-up set-aside group of the effect now resolving.
    Aside(Player),
    Supply,
    Trash,
    /// The cards a possessed player trashed in the possessed turn, set aside until after its
    /// Clean-up (Dominion-Alchemy-Rules p.5). Public.
    PossessedTrash(Player),
}

/// One deck position as the viewer knows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Position {
    Known(CardId),
    Unknown,
}

/// Whether `viewer` makes `owner`'s decisions in this turn, and so sees `owner`'s cards.
fn controls(s: &State, viewer: Player, owner: Player) -> bool {
    s.turn.kind == TurnKind::Possessed && s.turn.player == owner && s.turn.controller == viewer
}

/// Whether `viewer` sees what `owner` alone sees: its own cards, or those of a turn it controls.
fn sees_as(s: &State, viewer: Player, owner: Player) -> bool {
    viewer == owner || controls(s, viewer, owner)
}

/// Whether `viewer` knows the card `owner` drew last: it sees as `owner`, or it saw the card,
/// having seen its deck position or controlled the turn it was drawn in (`Own::drawn_seen`).
fn knows_drawn(s: &State, viewer: Player, owner: Player) -> bool {
    sees_as(s, viewer, owner) || s.zones.own[owner.index()].drawn_seen.by(viewer)
}

/// Replaces each frame field `viewer` may not know with `HIDDEN`.
struct Mask<'a, const N: usize> {
    s: &'a State,
    viewer: Player,
    /// Whether a frame holds the card each player drew last.
    drawn: [bool; Player::COUNT],
    unreached: u8,
    /// The places that hold each record, read in the same walk (`Zones::canonical_records`).
    places: Places<'a, N>,
}

impl<const N: usize> Hidden for Mask<'_, N> {
    fn drawn(&mut self, owner: Player, _types: Types, card: &mut Slot) {
        self.drawn[owner.index()] = true;
        if !knows_drawn(self.s, self.viewer, owner) {
            *card = HIDDEN;
        }
    }

    fn discarded(&mut self, owner: Player, _when: When, card: &mut Slot) {
        if !sees_as(self.s, self.viewer, owner) {
            *card = HIDDEN;
        }
    }

    fn unreached(&mut self, _what: &'static str) {
        self.unreached = self.unreached.saturating_add(1);
    }

    fn record(&mut self, r: &mut PlayRef) {
        self.places.record(r);
    }
}

impl<const N: usize> Mask<'_, N> {
    /// Masks the stack in place. A pending effect's frame cannot be rewritten in the table, so
    /// one that masking would change counts as unreached; `frames!` makes every `later` frame
    /// zero-sized, so none holds a card. Reads the places that hold each record on the way:
    /// masking changes no handle.
    fn frames(&mut self, masked: &mut State) {
        for p in [Player::P0, Player::P1].into_iter().filter(|&p| !sees_as(self.s, self.viewer, p)) {
            crate::turn::hide_waiting_discards(&mut masked.stack, p);
        }
        for f in masked.stack.as_mut_slice() {
            f.hidden(self);
        }
        for e in self.s.pending.entries() {
            if let Some(f) = e.frame {
                let mut copy = f;
                copy.hidden(self);
                if copy != f {
                    self.unreached = self.unreached.saturating_add(1);
                }
            }
        }
        for (place, ix) in self.s.pending.handles() {
            self.places.hold_at(1 << 32 | place, ix);
        }
    }
}

/// The places that hold a handle to each live record: a sum over the handles, each counted by
/// its place in the order the frames and the pending effects hold them.
struct Places<'a, const N: usize> {
    zones: &'a Zones,
    next: u64,
    /// By the rank of each live record (`Zones::live_rank`): at least as many as are live.
    at: [u64; N],
    /// A frame holds a handle, or a pending effect a host: the handles need moving.
    handles: bool,
}

impl<const N: usize> Places<'_, N> {
    /// The next place holds the records of `ixs` that are in play.
    fn hold(&mut self, ixs: impl Iterator<Item = usize>) {
        self.next += 1;
        for ix in ixs {
            self.hold_at(self.next, ix);
        }
    }

    /// `place` holds the record `ix`, if it is in play.
    fn hold_at(&mut self, place: u64, ix: usize) {
        self.handles = true;
        if self.zones.is_live(ix) {
            let k = self.zones.live_rank(ix);
            self.at[k] = self.at[k].wrapping_add(mix(place));
        }
    }

    /// The next place holds the record `r` names, if it is in play.
    fn record(&mut self, r: &PlayRef) {
        self.handles = true;
        let live = self.zones.live(*r);
        self.hold(live.into_iter());
    }
}

/// Moves each handle to the record's canonical index (`Zones::canonical_records`).
struct Moved<'a>(Relabel<'a>);

impl Hidden for Moved<'_> {
    fn drawn(&mut self, _owner: Player, _types: Types, _card: &mut Slot) {}

    fn unreached(&mut self, _what: &'static str) {}

    fn record(&mut self, r: &mut PlayRef) {
        *r = self.0.handle(*r);
    }

    fn repeater(&mut self, ix: &mut u8) {
        *ix = self.0.index_of(*ix);
    }
}

/// Puts the in-play records of `masked` in their canonical form, and every handle to them with
/// them: what a player observes of the records is a function of the records in play now, and
/// not of how many were played, nor which left play before (`Zones::canonical_records`).
/// `places` hold each record, read by `Mask::frames`; `refine` as `Zones::canonical_records`.
fn canonical_records<const N: usize>(masked: &mut State, places: &mut Places<'_, N>, refine: bool) {
    let mut moved = Moved(masked.zones.canonical_records(&mut places.at, refine));
    masked.pending.moved(|ix| moved.0.index_of(ix));
    if !places.handles {
        return;
    }
    for f in masked.stack.as_mut_slice() {
        f.hidden(&mut moved);
    }
    for e in masked.pending.entries_mut() {
        if let Some(f) = &mut e.frame {
            f.hidden(&mut moved);
        }
    }
}

fn plus(c: Counts, k: Slot) -> Counts {
    c.with(k, c.get(k) + 1)
}

/// `a` less `b`, kind by kind, never below zero.
fn minus(a: Counts, b: &Counts) -> Counts {
    let mut out = a;
    for (k, n) in a.iter() {
        out = out.with(k, n.saturating_sub(b.get(k)));
    }
    out
}

fn sum(a: Counts, b: &Counts) -> Counts {
    let mut out = a;
    for (k, n) in b.iter() {
        out = out.with(k, out.get(k) + n);
    }
    out
}

/// Leaves of a face-down mat the part `seen`, adds the rest to `unknown` and returns how many that
/// is. Most mats are empty at most decisions, and then nothing is read past the comparison.
fn hide_mat(mat: &mut Counts, seen: &Counts, unknown: &mut Counts) -> u16 {
    if *mat == Counts::default() {
        return 0;
    }
    let hidden = minus(*mat, seen);
    *unknown = sum(*unknown, &hidden);
    *mat = *seen;
    hidden.total()
}

/// Replaces the kind of every position `viewer` has not seen with `HIDDEN` and returns the
/// kinds replaced.
fn hide_unseen(deck: &mut Deck, viewer: Player) -> Counts {
    let mut kinds = Counts::default();
    for cell in &mut deck.cells[..deck.len as usize] {
        if let Some((k, seen)) = cell.card().filter(|(_, seen)| !seen.by(viewer)) {
            kinds = plus(kinds, k);
            *cell = Cell::known(HIDDEN, seen);
        }
    }
    kinds
}

/// The same for the other player's cards that wait set aside, which then go back in order: what
/// the viewer has not seen has no place among its group's cards.
fn hide_waiting(waiting: &mut [Waiting], viewer: Player) -> Counts {
    let mut kinds = Counts::default();
    for w in waiting.iter_mut() {
        if let Some((k, seen)) = w.card.card().filter(|(_, seen)| !seen.by(viewer)) {
            kinds = plus(kinds, k);
            w.card = Cell::known(HIDDEN, seen);
        }
    }
    waiting.sort_unstable();
    kinds
}

impl State {
    /// The observation of `viewer`: everything `viewer` may know and nothing else (module
    /// documentation). Defined at every decision. Each frame declares what it holds
    /// (`frame::Holds`), and the observation hides what `viewer` may not know: the card Library
    /// just drew is replaced for a viewer who is neither its owner nor the controller of the
    /// owner's turn. A field declared as unreached (one no accepted game holds at a decision) is
    /// left in place and counted in `Observation::unreached`.
    pub fn observe(&self, viewer: Player) -> Observation {
        self.observe_by(viewer, false)
    }

    /// `observe`, refining the records' colours even without links when `refine`
    /// (`Zones::canonical_records`).
    fn observe_by(&self, viewer: Player, refine: bool) -> Observation {
        let other = viewer.other();
        let mut masked = *self;
        masked.answers.keep_only(viewer);
        let own_unseen = hide_unseen(&mut masked.zones.own[viewer.index()].deck, viewer);
        let sees_hand = controls(self, viewer, other);
        let o = &mut masked.zones.own[other.index()];
        let mut unknown = hide_unseen(&mut o.deck, viewer);
        let hidden_village = hide_mat(&mut o.village, &o.village_seen, &mut unknown);
        let hidden_stranded = hide_mat(&mut o.stranded, &o.stranded_seen, &mut unknown);
        // A controller of this turn saw which play set which card aside in it, and not in turns before,
        // whose effects are over once the turn's start is.
        if !sees_hand || self.turn.phase == Phase::Start {
            masked.pending.hide_aside(other);
        }
        if !masked.zones.waiting.as_slice().is_empty() {
            unknown = sum(unknown, &hide_waiting(masked.zones.waiting.as_mut_slice(), viewer));
        }
        let o = &mut masked.zones.own[other.index()];
        unknown = sum(unknown, &o.deck.pool);
        o.deck.pool = Counts::default();
        let discard = minus(o.discard, &o.discard_seen);
        unknown = sum(unknown, &discard);
        o.discard = o.discard_seen;
        let mut hidden_hand = 0;
        if !sees_hand {
            let hand = minus(o.hand, &o.hand_seen);
            hidden_hand = hand.total();
            unknown = sum(unknown, &hand);
            o.hand = o.hand_seen;
            o.selected = Counts::default();
        }
        // The work arrays of the records hold the live ones only (the most measured at once is 71).
        let unreached = match self.zones.live_records() {
            0..=16 => mask_frames::<16>(self, viewer, &mut masked, refine),
            17..=64 => mask_frames::<64>(self, viewer, &mut masked, refine),
            _ => mask_frames::<IN_PLAY_CAP>(self, viewer, &mut masked, refine),
        };
        Observation {
            viewer,
            masked,
            unknown,
            hidden_hand,
            hidden_discard: discard.total(),
            hidden_village,
            hidden_stranded,
            own_unseen,
            unreached,
        }
    }
}

/// Masks the frames of `masked`, a copy of `s`, for `viewer`, and puts its records in their
/// canonical form, with work arrays of `N`, at least the number of records in play. Returns the
/// count of fields left unreached.
///
/// Who saw the card a player drew last (`Own::drawn_seen`) stays only while a frame holds that
/// card. After that it is history: the marks of the hand hold what the viewer knows of the cards
/// there, not which of them came last.
fn mask_frames<const N: usize>(s: &State, viewer: Player, masked: &mut State, refine: bool) -> u8 {
    let places = Places { zones: &s.zones, next: 0, at: [0; N], handles: false };
    let mut mask = Mask { s, viewer, drawn: [false; Player::COUNT], unreached: 0, places };
    mask.frames(masked);
    for (o, _) in masked.zones.own.iter_mut().zip(mask.drawn).filter(|(_, held)| !held) {
        o.drawn_seen = Seen::NOBODY;
    }
    canonical_records(masked, &mut mask.places, refine);
    mask.unreached
}

/// Deals cards out of a multiset through `Chance`, one at a time, each card left equally likely.
struct Dealer<'a> {
    chance: &'a mut dyn Chance,
}

impl Dealer<'_> {
    /// One card of `left` for `player`, taken out of `left`. `left` is not empty: `determinize`
    /// asks exactly as many cards as the multiset holds.
    fn one(&mut self, s: &State, player: Player, left: &mut Counts) -> Slot {
        let ev = DrawEvent { player, kind: DrawKind::Deck, kinds: &s.kinds, pool: left };
        let pick = self.chance.card(&ev).0;
        let k = if left.get(pick) > 0 { pick } else { left.iter().next().expect("a card left to deal").0 };
        *left = left.with(k, left.get(k) - 1);
        k
    }

    /// Gives each position of `player`'s deck that `viewer` has not seen a card of `left`.
    fn positions(&mut self, s: &mut State, player: Player, viewer: Player, left: &mut Counts) {
        for ix in 0..s.zones.own[player.index()].deck.len as usize {
            let cell = s.zones.own[player.index()].deck.cells[ix];
            if let Some((_, seen)) = cell.card().filter(|(_, seen)| !seen.by(viewer)) {
                let k = self.one(s, player, left);
                s.zones.own[player.index()].deck.cells[ix] = Cell::known(k, seen);
            }
        }
    }
}

/// Deals each frame field `Mask` hid. A drawn card is one of the hidden cards of its owner's hand
/// with the declared types: it is dealt first, from the unknown cards of those types, and the
/// rest of the hand after it. Every deal of the distinct unknown cards in which the drawn card
/// has its types is then equally likely.
struct Fill<'a, 'b, 'c> {
    s: &'a State,
    viewer: Player,
    deal: &'b mut Dealer<'c>,
    left: &'a mut Counts,
    /// The cards dealt to the owner's hand.
    hand: Counts,
}

impl Hidden for Fill<'_, '_, '_> {
    fn drawn(&mut self, owner: Player, types: Types, card: &mut Slot) {
        if knows_drawn(self.s, self.viewer, owner) {
            return;
        }
        let mut of_types = Counts::default();
        for (k, n) in self.left.iter() {
            if self.s.types_of(k).has(types) {
                of_types = of_types.with(k, n);
            }
        }
        assert!(of_types.total() > 0, "the drawn card's types match no hidden card of its owner");
        let k = self.deal.one(self.s, owner, &mut of_types);
        *self.left = self.left.with(k, self.left.get(k) - 1);
        self.hand = plus(self.hand, k);
        *card = k;
    }

    fn unreached(&mut self, _what: &'static str) {}
}

/// Gives each window about a card of a discard whose cards the viewer did not see one of the cards
/// dealt to that discard pile whose own trigger the window offers. A deal without one leaves the
/// window no choice, and `Observation::determinize` deals again.
struct Discarded<'a, 'c> {
    s: &'a State,
    viewer: Player,
    deal: &'a mut Dealer<'c>,
}

impl Hidden for Discarded<'_, '_> {
    fn drawn(&mut self, _owner: Player, _types: Types, _card: &mut Slot) {}

    fn discarded(&mut self, owner: Player, when: When, card: &mut Slot) {
        if sees_as(self.s, self.viewer, owner) {
            return;
        }
        let there = self.s.zones.own[owner.index()].discard;
        let mut acting = Counts::default();
        for (k, n) in there.iter().filter(|&(k, _)| crate::turn::own_trigger(self.s, k, when).is_some()) {
            acting = acting.with(k, n);
        }
        if acting.total() > 0 {
            *card = self.deal.one(self.s, owner, &mut acting);
        }
    }

    fn unreached(&mut self, _what: &'static str) {}
}

impl Observation {
    pub fn viewer(&self) -> Player {
        self.viewer
    }

    /// One complete state that agrees with this observation, which the caller steps with its own
    /// `Chance`. The result holds no generator and none of the real game's hidden cards.
    ///
    /// Uniform in this sense: the other player's `unknown` cards, taken as distinct cards, are
    /// dealt in a uniformly random order into the hidden places of their hand, their discard
    /// pile, the deck positions the viewer has not seen, and the unknown part of their deck; and
    /// the viewer's own unseen positions get a uniformly random order of `own_unseen`. Every
    /// deal consistent with the sizes, the marks, the seen positions, the frame fields hidden
    /// from the viewer (a card Library drew has its types), and the paused decision is equally
    /// likely. The paused decision of the other player has a legal choice in the real game, so a
    /// deal that leaves it none (a Moat window with no Moat in hand, Bureaucrat with no Victory
    /// card) is dealt again: rejection keeps the deals that remain equally likely. The sample
    /// ignores everything a real posterior would weigh: the other player's past choices, how
    /// likely each deal made the public chance outcomes (which card `Chance` showed on top of a
    /// discard pile), and that with `Rules::auto_single` a returned decision offered two choices
    /// or more unless it was the first of its turn (design document, the decisions the other
    /// player sees).
    pub fn determinize(&self, chance: &mut dyn Chance) -> State {
        for _ in 0..1_000_000 {
            let s = self.deal(chance);
            if s.decision().is_none_or(|_| !s.legal().is_empty()) {
                return s;
            }
        }
        panic!("no deal of the hidden cards in a million gives the paused decision a legal choice")
    }

    fn deal(&self, chance: &mut dyn Chance) -> State {
        let (v, o) = (self.viewer, self.viewer.other());
        let mut s = self.masked;
        let mut deal = Dealer { chance };
        let mut left = self.own_unseen;
        deal.positions(&mut s, v, v, &mut left);
        let mut left = self.unknown;
        let mut stack = s.stack;
        let mut fill = Fill { s: &s, viewer: v, deal: &mut deal, left: &mut left, hand: Counts::default() };
        for f in stack.as_mut_slice() {
            f.hidden(&mut fill);
        }
        let drawn = fill.hand;
        assert!(drawn.total() <= self.hidden_hand, "a hidden frame card with no hidden card in hand to be");
        s.stack = stack;
        s.zones.own[o.index()].hand = sum(s.zones.own[o.index()].hand, &drawn);
        for _ in drawn.total()..self.hidden_hand {
            let k = deal.one(&s, o, &mut left);
            s.zones.own[o.index()].hand = plus(s.zones.own[o.index()].hand, k);
        }
        for _ in 0..self.hidden_discard {
            let k = deal.one(&s, o, &mut left);
            s.zones.own[o.index()].discard = plus(s.zones.own[o.index()].discard, k);
        }
        for _ in 0..self.hidden_village {
            let k = deal.one(&s, o, &mut left);
            s.zones.own[o.index()].village = plus(s.zones.own[o.index()].village, k);
        }
        for _ in 0..self.hidden_stranded {
            let k = deal.one(&s, o, &mut left);
            s.zones.own[o.index()].stranded = plus(s.zones.own[o.index()].stranded, k);
        }
        for i in 0..s.zones.waiting.as_slice().len() {
            if let Some((_, seen)) = s.zones.waiting.as_slice()[i].card.card().filter(|(_, seen)| !seen.by(v)) {
                let k = deal.one(&s, o, &mut left);
                s.zones.waiting.as_mut_slice()[i].card = Cell::known(k, seen);
            }
        }
        let mut next = [0; Player::COUNT];
        let State { pending, zones, .. } = &mut s;
        pending.reveal(|p| {
            let of = zones.waiting.as_slice().iter().filter(|w| w.group == Group::haven(p));
            let card = of.filter_map(|w| w.card.card()).nth(next[p.index()]);
            next[p.index()] += 1;
            card.map(|(k, _)| k)
        });
        s.zones.waiting.as_mut_slice().sort_unstable();
        deal.positions(&mut s, o, v, &mut left);
        s.zones.own[o.index()].deck.pool = left;
        let mut stack = s.stack;
        for f in stack.as_mut_slice() {
            f.hidden(&mut Discarded { s: &s, viewer: v, deal: &mut deal });
        }
        s.stack = stack;
        s
    }

    /// The decision in progress: who decides, for whom, and its kind. `None` when the game is
    /// over.
    pub fn decision(&self) -> Option<Decision> {
        self.masked.decision()
    }

    /// The legal choices, when the viewer is the one deciding.
    pub fn legal(&self) -> Option<Legal> {
        self.decision().filter(|d| d.actor == self.viewer).map(|_| self.masked.legal())
    }

    pub fn result(&self) -> Option<GameResult> {
        self.masked.result
    }

    pub fn phase(&self) -> Phase {
        self.masked.turn.phase
    }

    /// Who takes the turn in progress.
    pub fn turn_player(&self) -> Player {
        self.masked.turn.player
    }

    pub fn turn_number(&self) -> u16 {
        self.masked.turn.number
    }

    /// Actions the turn in progress has left. This reader and the ones of the turn below give
    /// what every player at the table can count, so both players' observations answer the same.
    pub fn actions(&self) -> u8 {
        self.masked.turn.actions
    }

    pub fn buys(&self) -> u8 {
        self.masked.turn.buys
    }

    pub fn coins(&self) -> u16 {
        self.masked.turn.coins
    }

    pub fn potions(&self) -> u8 {
        self.masked.turn.potions
    }

    /// Something was bought this turn: no more Treasures.
    pub fn bought(&self) -> bool {
        self.masked.turn.bought
    }

    /// The turn in progress is the extra turn Outpost gives.
    pub fn outpost_turn(&self) -> bool {
        self.masked.turn.kind == TurnKind::Outpost
    }

    /// The turn in progress is under Possession: the other player makes its decisions.
    pub fn possessed_turn(&self) -> bool {
        self.masked.turn.kind == TurnKind::Possessed
    }

    /// The turn before this one was the turn player's too, which Outpost's limit reads.
    pub fn previous_turn_same_player(&self) -> bool {
        self.masked.turn.previous_was_mine
    }

    pub fn outpost_played(&self) -> bool {
        self.masked.turn.has(Flag::OutpostPlayed)
    }

    /// Deluded holds this Buy phase: no Action may be bought.
    pub fn no_action_buys(&self) -> bool {
        self.masked.turn.has(Flag::NoActionBuys)
    }

    /// Envious holds this Buy phase: Silver and Gold make one coin each.
    pub fn envious_treasure(&self) -> bool {
        self.masked.turn.has(Flag::EnviousTreasure)
    }

    /// Cards this turn's Clean-up draws.
    pub fn cleanup_draw(&self) -> u8 {
        self.masked.turn.cleanup_draw
    }

    /// Each card played this turn with its number of plays so far, at most 255; a card not
    /// played is not listed. In no order a caller may rely on.
    pub fn plays(&self) -> impl Iterator<Item = (CardId, u8)> + '_ {
        self.masked.turn.played.iter().map(|(k, n)| (self.masked.id(k), n))
    }

    /// Cards in `zone`. Every size is in the observation.
    pub fn size(&self, zone: Zone) -> u16 {
        let other = self.viewer.other();
        match zone {
            Zone::Hand(p) if p == other => self.masked.zones.size(Loc::Hand(p)) + self.hidden_hand,
            Zone::Discard(p) if p == other => self.masked.zones.size(Loc::Discard(p)) + self.hidden_discard,
            Zone::VillageMat(p) if p == other => self.masked.zones.size(Loc::VillageMat(p)) + self.hidden_village,
            Zone::Stranded(p) if p == other => self.masked.zones.size(Loc::Stranded(p)) + self.hidden_stranded,
            Zone::Waiting(p) => self.waiting(p).count() as u16,
            _ => self.masked.zones.size(self.loc(zone)),
        }
    }

    /// Cards of `card` in `zone` that the viewer knows are there: all of them in the viewer's
    /// own zones and in the public ones; the ones the marks prove in the other player's hand and
    /// discard pile; the positions the viewer has seen in the other player's deck. 0 for a card
    /// not in this game.
    pub fn known(&self, zone: Zone, card: CardId) -> u8 {
        let Some(k) = self.masked.slot_of(card) else { return 0 };
        match zone {
            Zone::Deck(p) => {
                let deck = &self.masked.zones.own[p.index()].deck;
                let seen = deck.cells[..deck.len as usize]
                    .iter()
                    .filter(|c| matches!(c.card(), Some((kind, seen)) if kind == k && seen.by(self.viewer)))
                    .count() as u8;
                let unseen = if p == self.viewer { deck.pool.get(k) + self.own_unseen.get(k) } else { 0 };
                seen + unseen
            }
            Zone::Waiting(p) => self.waiting(p).filter(|&c| c == Some(k)).count() as u8,
            Zone::Supply => self.masked.zones.surely_in_supply().get(k),
            _ => self.masked.zones.count(self.loc(zone), k),
        }
    }

    /// The kinds of the game, public from setup: entry `i` names what entry `i` of `known_by_kind`
    /// and `unknown_by_kind` counts. In the engine's order, and with Way of the Mouse's card.
    pub fn kinds(&self) -> &[CardId] {
        &self.masked.kinds.ids[..self.masked.kinds.len()]
    }

    /// `known(zone, c)` for every kind `c` of the game at once, by `kinds`; 0 past the last.
    pub fn known_by_kind(&self, zone: Zone) -> [u8; MAX_KINDS] {
        let mut n = [0; MAX_KINDS];
        match zone {
            Zone::Deck(p) => {
                let deck = &self.masked.zones.own[p.index()].deck;
                for (k, _) in deck.cells[..deck.len as usize]
                    .iter()
                    .filter_map(|c| c.card())
                    .filter(|(_, seen)| seen.by(self.viewer))
                {
                    n[k.index()] += 1;
                }
                if p == self.viewer {
                    for (k, m) in deck.pool.iter().chain(self.own_unseen.iter()) {
                        n[k.index()] += m;
                    }
                }
            }
            Zone::Waiting(p) => self.waiting(p).flatten().for_each(|k| n[k.index()] += 1),
            Zone::Supply => n = self.masked.zones.surely_in_supply().by_slot(),
            _ => n = self.masked.zones.counts(self.loc(zone)).by_slot(),
        }
        n
    }

    /// `unknown(c)` for every kind `c` of the game at once, by `kinds`; 0 past the last.
    pub fn unknown_by_kind(&self) -> [u8; MAX_KINDS] {
        self.unknown.by_slot()
    }

    pub fn discard_top(&self, p: Player) -> Option<CardId> {
        self.masked.zones.own[p.index()].discard_top.map(|k| self.masked.id(k))
    }

    /// Position `i` from the top of `p`'s deck (0 is the top); `None` past its end.
    pub fn deck_position(&self, p: Player, i: u16) -> Option<Position> {
        let deck = &self.masked.zones.own[p.index()].deck;
        let ix = (deck.len as usize).checked_sub(i as usize + 1)?;
        Some(match deck.cells[ix].card() {
            Some((k, seen)) if seen.by(self.viewer) => Position::Known(self.masked.id(k)),
            _ => Position::Unknown,
        })
    }

    /// Which of the top `SHOWN_DEPTH` cards of `p`'s deck the other player has seen: bit `i` for
    /// position `i` from the top. Public, as who looks at a card and who sees it put there is.
    pub fn deck_shown(&self, p: Player) -> u16 {
        let deck = &self.masked.zones.own[p.index()].deck;
        let top = deck.cells[..deck.len as usize].iter().rev().take(SHOWN_DEPTH).enumerate();
        let seen = top.filter(|(_, c)| c.card().is_some_and(|(_, seen)| seen.by(self.viewer.other())));
        seen.fold(0, |bits, (i, _)| bits | 1 << i)
    }

    /// Way of the Mouse's card, set aside for the game with no owner: public to both players all
    /// game (Dominion-Menagerie-Rules p.14). `None` in a game without the Way. No zone holds it;
    /// the encoding's `mouse` field carries it (version 2).
    pub fn mouse(&self) -> Option<CardId> {
        let m = self.masked.landscapes.mouse?;
        (self.masked.zones.unowned_aside().get(m) > 0).then(|| self.masked.id(m))
    }

    /// `p`'s Inheritance, public to both players all game: `None` until `p` buys it, then the
    /// card under `p`'s Estate token (`None` when no card qualified). No zone holds that card;
    /// the encoding's `inherited_bought` and `inherited_card` fields carry it (version 2).
    pub fn inherited(&self, p: Player) -> Option<Option<CardId>> {
        match self.masked.inherited(p) {
            Heir::NotBought => None,
            Heir::Bought(k) => Some(k.map(|k| self.masked.id(k))),
        }
    }

    /// `p`'s Debt tokens: public to both players, as every token is.
    pub fn debt(&self, p: Player) -> u32 {
        self.masked.tokens[p.index()].debt
    }

    /// `p`'s Coffers: public to both players.
    pub fn coffers(&self, p: Player) -> u16 {
        self.masked.coffers(p)
    }

    /// `p`'s Villagers: public to both players.
    pub fn villagers(&self, p: Player) -> u16 {
        self.masked.villagers(p)
    }

    /// `p`'s Favors: public to both players.
    pub fn favors(&self, p: Player) -> u16 {
        self.masked.favors(p)
    }

    /// The Sun tokens left on the Prophecy: public. 0 once it has come true, and without one.
    pub fn sun(&self) -> u8 {
        self.masked.landscapes.sun
    }

    /// Whether `p` holds their -1 Card token.
    pub fn minus_card(&self, p: Player) -> bool {
        self.masked.has_minus_card(p)
    }

    /// Whether `p` holds their -1 coin token.
    pub fn minus_coin(&self, p: Player) -> bool {
        self.masked.has_minus_coin(p)
    }

    /// Whether `p`'s Journey token lies face down.
    pub fn journey_face_down(&self, p: Player) -> bool {
        self.masked.journey_face_down(p)
    }

    /// `p`'s victory tokens (Tomb): public to both players, as every token is.
    pub fn vp_tokens(&self, p: Player) -> i16 {
        self.masked.tokens[p.index()].vp
    }

    /// The Boons set aside face up for Druid, public to both players all game: ascending, and
    /// empty in a game without Druid.
    pub fn druid_boons(&self) -> impl Iterator<Item = CardId> + '_ {
        self.masked.fate.druid.iter().flatten().map(|b| b.id())
    }

    /// The States `p` holds, by the side that is up: public to both players.
    pub fn states(&self, p: Player) -> impl Iterator<Item = StateCard> + '_ {
        StateCard::ALL.into_iter().filter(move |&st| self.masked.holds_state(p, st))
    }

    /// Who holds an Artifact: public to both players.
    pub fn holder(&self, a: Artifact) -> Option<Player> {
        self.masked.holder(a)
    }

    /// The Projects `p` has a cube on: public to both players.
    pub fn projects(&self, p: Player) -> impl Iterator<Item = CardId> + '_ {
        let ids = self.landscapes().iter().enumerate();
        ids.filter(move |&(i, _)| self.masked.owns(p, i as u8)).map(|(_, &c)| c)
    }

    /// Whether the game has the Hexes, and with them the States (a Doom card is in it).
    pub(crate) fn has_hexes(&self) -> bool {
        self.masked.fate.hexes | self.masked.fate.hexes_discard != 0
    }

    /// The Hexes in the Hex discard pile, public to both players as each was turned over:
    /// ascending, since the order has no meaning.
    pub fn hex_discard(&self) -> impl Iterator<Item = CardId> + '_ {
        HEXES.into_iter().enumerate().filter(|&(i, _)| self.masked.fate.hexes_discard >> i & 1 != 0).map(|(_, c)| c)
    }

    /// The Traits of the game and the pile each is on: public from setup.
    pub fn traits(&self) -> impl Iterator<Item = (CardId, CardId)> + '_ {
        let l = &self.masked.landscapes;
        l.traits.as_slice().iter().map(|&(pile, i)| (l.ids.as_slice()[i as usize], self.masked.id(pile)))
    }

    /// The pile Obelisk chose at setup, public from then on. `None` without Obelisk or an Action
    /// pile.
    pub fn obelisk(&self) -> Option<CardId> {
        self.masked.obelisk_pile().map(|k| self.masked.id(k))
    }

    /// The cards both players know of the Supply pile that holds, or held, `card`, from the top down;
    /// only the first can be bought, gained or named. Every player may look through a split pile or
    /// the Castles (Dominion-Empires-Rules p.5), so there it is the whole pile. A shuffled pile has
    /// `face_down` cards more, below these.
    pub fn pile(&self, card: CardId) -> Vec<CardId> {
        let s = &self.masked;
        let Some(k) = s.slot_of(card).filter(|&k| s.zones.has_pile(k)) else { return Vec::new() };
        let column = s.zones.column(k).map(|cards| cards.iter().rev().map(|&c| s.id(c)).collect());
        column.unwrap_or_else(|| vec![card; usize::from(s.count(Loc::Supply, k))])
    }

    /// How many cards lie face down in the Supply pile that holds, or held, `card`, and the cards
    /// they are out of, by kind (Dominion-Rules-DarkAges p.3). Their order is nobody's knowledge. Of
    /// the Knights it is known which are left; the Ruins of a game are ten out of fifty. `(0, [])`
    /// for every other pile.
    pub fn face_down(&self, card: CardId) -> (u8, Vec<(CardId, u8)>) {
        let s = &self.masked;
        let Some(k) = s.slot_of(card).filter(|&k| s.zones.has_pile(k)) else { return (0, Vec::new()) };
        let (n, of) = s.zones.face_down(k);
        (n, of.iter().map(|(k, copies)| (s.id(k), copies)).collect())
    }

    /// The card that names the first Supply pile of several kinds, empty or not.
    pub(crate) fn first_of_columns(&self) -> Option<CardId> {
        self.masked.zones.column_names().next().map(|k| self.masked.id(k))
    }

    /// The landscapes of the game (Events, Landmarks, Ways, Traits), in the order the kingdom named them:
    /// public to both players all game, as every landscape is.
    pub fn landscapes(&self) -> &[CardId] {
        self.masked.landscapes.ids.as_slice()
    }

    /// The other player's cards of `card` whose place among their hand, discard pile and deck
    /// the viewer cannot tell.
    pub fn unknown(&self, card: CardId) -> u8 {
        self.masked.slot_of(card).map_or(0, |k| self.unknown.get(k))
    }

    /// The cards the actor has picked so far in the set the decision in progress takes one card at a
    /// time, each kind with its number. They still lie where they were. Empty for a viewer who may
    /// not know the picks.
    pub fn picked(&self) -> impl Iterator<Item = (CardId, u8)> + '_ {
        let picks = self.decision().map(|d| self.masked.zones.selected(d.subject));
        self.named(picks)
    }

    /// How often the actor has chosen each mode so far in the effect that asks: entry `m` for mode
    /// `m`. All 0 for the other player, and when no card asks.
    pub fn answered(&self) -> [u8; EFFECT_MODES] {
        self.masked.answered()
    }

    /// The plays that effects in progress still owe, by card: once the play that resolves now is
    /// over, a Throne Room plays its card again. The innermost first, a card once for each effect
    /// that owes it. Public: every player saw the card played.
    pub fn plays_owed(&self) -> impl Iterator<Item = (CardId, u8)> + '_ {
        self.masked.stack.as_slice().iter().rev().filter_map(|f| match *f {
            Frame::Engine(
                EngineFrame::Resolved { me, plays_left, .. } | EngineFrame::NextPlay { me, plays_left, .. },
            ) if plays_left > 0 => Some((self.masked.id(me.card()), plays_left)),
            _ => None,
        })
    }

    /// The cards of the viewer's own hand the other player knows are there, each kind with its
    /// number. The viewer may know it: a card is marked when an event both players saw showed it to
    /// the other player, and the marks leave by what that player sees go (`Zones::apply`).
    pub fn hand_shown(&self) -> impl Iterator<Item = (CardId, u8)> + '_ {
        self.named(Some(&self.masked.zones.own[self.viewer.index()].hand_seen))
    }

    /// As `hand_shown`, of the viewer's own discard pile.
    pub fn discard_shown(&self) -> impl Iterator<Item = (CardId, u8)> + '_ {
        self.named(Some(&self.masked.zones.own[self.viewer.index()].discard_seen))
    }

    fn named<'a>(&'a self, of: Option<&'a Counts>) -> impl Iterator<Item = (CardId, u8)> + 'a {
        of.into_iter().flat_map(|c| c.iter()).map(|(k, n)| (self.masked.id(k), n))
    }

    /// The public part of the game for in-crate readers (the turn, tokens, pending effects,
    /// landscapes). Its hidden zones hold only what the viewer knows; read those through
    /// `size`, `known`, `deck_position` and `unknown`.
    #[cfg(test)]
    pub(crate) fn public(&self) -> &State {
        &self.masked
    }

    /// Frame fields the viewer may not know that this observation could not hide (`Mask`), and
    /// that it and every sample of it therefore hold. 0 at every decision of a game of the cards
    /// setup accepts, and the observation check fails otherwise. Public, so that a caller that
    /// hands observations to an agent can refuse one that is not 0.
    pub fn unreached(&self) -> u8 {
        self.unreached
    }

    /// The first part of two observations of one viewer that differs, by name, for a failure
    /// message.
    pub(crate) fn first_difference(&self, other: &Observation) -> Option<String> {
        let (a, b) = (&self.masked, &other.masked);
        let mut parts: Vec<(String, bool)> = vec![
            ("viewer".into(), self.viewer != other.viewer),
            ("unknown".into(), self.unknown != other.unknown),
            ("hidden_hand".into(), self.hidden_hand != other.hidden_hand),
            ("hidden_discard".into(), self.hidden_discard != other.hidden_discard),
            ("hidden_village".into(), self.hidden_village != other.hidden_village),
            ("hidden_stranded".into(), self.hidden_stranded != other.hidden_stranded),
            ("the cards that wait set aside".into(), a.zones.waiting != b.zones.waiting),
            ("own_unseen".into(), self.own_unseen != other.own_unseen),
            ("unreached".into(), self.unreached != other.unreached),
        ];
        for p in [Player::P0, Player::P1] {
            let (x, y) = (&a.zones.own[p.index()], &b.zones.own[p.index()]);
            let n = p.index();
            parts.extend([
                (format!("P{n} hand"), x.hand != y.hand),
                (format!("P{n} hand marks"), x.hand_seen != y.hand_seen),
                (format!("P{n} discard"), x.discard != y.discard),
                (format!("P{n} discard marks"), x.discard_seen != y.discard_seen),
                (format!("P{n} discard top"), x.discard_top != y.discard_top),
                (format!("P{n} deck"), x.deck != y.deck),
                (format!("P{n} Native Village mat"), (x.village, x.village_seen) != (y.village, y.village_seen)),
                (format!("P{n} selection"), x.selected != y.selected),
            ]);
        }
        let (sa, sb) = (a.stack.as_slice(), b.stack.as_slice());
        let at = sa.iter().zip(sb).position(|(x, y)| x != y).unwrap_or(sa.len().min(sb.len()));
        parts.extend([
            ("the order of a Supply pile".into(), !a.zones.columns().eq(b.zones.columns())),
            ("the order of play".into(), !a.zones.play_order().eq(b.zones.play_order())),
            ("zones".into(), a.zones != b.zones),
            (format!("the frame stack at {at}: {:?} against {:?}", sa.get(at), sb.get(at)), a.stack != b.stack),
            ("pending".into(), a.pending != b.pending),
            ("turn".into(), a.turn != b.turn),
            ("extra".into(), a.extra != b.extra),
            ("tokens".into(), a.tokens != b.tokens),
            ("landscapes".into(), a.landscapes != b.landscapes),
            ("fate".into(), a.fate != b.fate),
            ("result".into(), a.result != b.result),
            ("rules or kinds".into(), a.rules != b.rules || a.kinds != b.kinds),
        ]);
        parts.into_iter().find_map(|(name, differs)| differs.then_some(name))
    }

    /// The cards `p`'s effects set aside face down, `None` for one the viewer has not seen.
    fn waiting(&self, p: Player) -> impl Iterator<Item = Option<Slot>> + '_ {
        let of = self.masked.zones.waiting.as_slice().iter().filter(move |w| w.group.owner() == p);
        of.map(|w| w.card.card().filter(|(_, seen)| seen.by(self.viewer)).map(|(k, _)| k))
    }

    /// Where the zones hold `zone`, for every zone but `Waiting`, which is several groups.
    fn loc(&self, zone: Zone) -> Loc {
        match zone {
            Zone::Hand(p) => Loc::Hand(p),
            Zone::Deck(p) => Loc::Deck(p),
            Zone::Discard(p) => Loc::Discard(p),
            Zone::InPlay(p) => Loc::InPlay(p),
            Zone::Tavern(p) => Loc::Tavern(p),
            Zone::IslandMat(p) => Loc::IslandMat(p),
            Zone::VillageMat(p) => Loc::VillageMat(p),
            Zone::Stranded(p) => Loc::Stranded(p),
            Zone::Waiting(_) => unreachable!("read by `waiting`"),
            Zone::Aside(p) => Loc::Aside(p),
            Zone::Supply => Loc::Supply,
            Zone::Trash => Loc::Trash,
            Zone::PossessedTrash(p) => Loc::PossessedTrash(p),
        }
    }
}

#[cfg(test)]
impl Observation {
    /// One hidden card more in the other player's hand than the observation leaves unplaced: an
    /// observation off by one, for the identity check's test (`obscheck.rs`).
    pub(crate) fn with_hidden_hand_off_by_one(mut self) -> Observation {
        self.hidden_hand += 1;
        self
    }
}

/// The observation is not a state: no function that steps a game takes one.
///
/// ```
/// use dominion_engine::{Choice, Kingdom, Player, Rng, Rules};
/// let mut rng = Rng::new(1);
/// let mut s = Kingdom::from_names(&[], &[]).unwrap().start(Rules::default(), &mut rng).unwrap();
/// let _view = s.observe(Player::P0);
/// s.step(Choice::Stop, &mut rng).unwrap();
/// ```
///
/// ```compile_fail
/// use dominion_engine::{Choice, Kingdom, Player, Rng, Rules};
/// let mut rng = Rng::new(1);
/// let s = Kingdom::from_names(&[], &[]).unwrap().start(Rules::default(), &mut rng).unwrap();
/// let mut view = s.observe(Player::P0);
/// view.step(Choice::Stop, &mut rng).unwrap();
/// ```
#[cfg(doc)]
pub struct NotAState;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::encode;
    use crate::ids::id;
    use crate::selfcheck::{choose, Agent, Capped};
    use crate::setup::Kingdom;
    use crate::state::{HostSet, Rules};
    use crate::turn::Outcome;
    use crate::zones::Move;
    use crate::{Choice, Rng};

    const P0: Player = Player::P0;
    const P1: Player = Player::P1;

    /// A game of the base piles, Village and Smithy at P0's first decision, with `auto_single`
    /// off so that every phase asks.
    fn game(seed: u64) -> (State, Capped) {
        let mut rng = Capped::test(seed);
        let k = Kingdom::from_names(&["Village", "Smithy"], &[]).expect("runs");
        let s = k.start(Rules { auto_single: false }, &mut rng).expect("setup");
        (s, rng)
    }

    fn mv(s: &mut State, rng: &mut Capped, owner: Player, m: Move) -> Outcome {
        let kinds = s.kinds;
        s.zones.apply(&kinds, owner, owner, m, rng)
    }

    fn slot(s: &State, c: CardId) -> Slot {
        s.slot_of(c).expect("in the game")
    }

    fn all_cards(s: &State) -> Vec<CardId> {
        s.kinds.slots().map(|k| s.id(k)).collect()
    }

    /// A state the same to every player but `p`: one card of `p`'s hand traded with a card of
    /// another kind from the unknown part of `p`'s deck. `None` when no such trade exists.
    fn traded(s: &State, p: Player) -> Option<State> {
        let mut t = *s;
        let o = &mut t.zones.own[p.index()];
        let (give, _) = o.hand.iter().find(|&(k, n)| n > o.hand_seen.get(k))?;
        let (take, _) = o.deck.pool.iter().find(|&(k, _)| k != give)?;
        o.hand = plus(o.hand.with(give, o.hand.get(give) - 1), take);
        o.deck.pool = plus(o.deck.pool.with(take, o.deck.pool.get(take) - 1), give);
        Some(t)
    }

    /// The spent tokens are public: either viewer reads what each player holds. No pair of worlds
    /// shows a reader that gives the same wrong answer in both.
    #[test]
    fn the_observation_gives_each_player_s_tokens() {
        use crate::selfcheck::kit::{Game, P0, P1};
        use crate::state::Tokens;
        let mut g = Game::new(&["Baker", "Relic"]);
        g.set_tokens(P0, 2, 3, Tokens::MINUS_CARD);
        g.set_tokens(P1, 4, 5, Tokens::MINUS_COIN);
        for viewer in [P0, P1] {
            let o = g.s.observe(viewer);
            let got = [P0, P1].map(|p| (o.coffers(p), o.villagers(p), o.minus_card(p), o.minus_coin(p)));
            assert_eq!(got, [(2, 3, true, false), (4, 5, false, true)], "{viewer:?}");
        }
    }

    #[test]
    fn the_viewer_s_own_hand_in_full() {
        let (s, _) = game(1);
        let view = s.observe(P0);
        for c in all_cards(&s) {
            assert_eq!(view.known(Zone::Hand(P0), c), s.count(Loc::Hand(P0), slot(&s, c)), "{}", c.name());
        }
        assert_eq!(view.size(Zone::Hand(P0)), 5);
    }

    /// Dominion2nd p.9: a player may count the own deck; the contents follow from what the player
    /// saw move (perfect recall). A position the owner looked at is known.
    #[test]
    fn the_viewer_s_own_deck_its_size_contents_and_the_positions_it_has_seen() {
        let (mut s, mut rng) = game(2);
        mv(&mut s, &mut rng, P0, Move::Look(2));
        let view = s.observe(P0);
        assert_eq!(view.size(Zone::Deck(P0)), 5);
        for c in all_cards(&s) {
            assert_eq!(view.known(Zone::Deck(P0), c), s.count(Loc::Deck(P0), slot(&s, c)), "{}", c.name());
        }
        for i in 0..2u8 {
            let top = s.known_top(P0, i).map(|k| s.id(k)).expect("looked at");
            assert_eq!(view.deck_position(P0, i as u16), Some(Position::Known(top)));
            assert_eq!(
                s.observe(P1).deck_position(P0, i as u16),
                Some(Position::Unknown),
                "the other player did not look"
            );
        }
        assert_eq!(view.deck_position(P0, 2), Some(Position::Unknown));
        assert_eq!(view.deck_position(P0, 5), None);
    }

    #[test]
    fn the_viewer_s_own_discard_pile_in_full_and_the_other_s_size() {
        let (mut s, mut rng) = game(3);
        for p in [P0, P1] {
            mv(&mut s, &mut rng, p, Move::Cleanup(HostSet::EMPTY));
        }
        let view = s.observe(P0);
        for c in all_cards(&s) {
            assert_eq!(view.known(Zone::Discard(P0), c), s.count(Loc::Discard(P0), slot(&s, c)), "{}", c.name());
        }
        for p in [P0, P1] {
            for (zone, at) in
                [(Zone::Hand(p), Loc::Hand(p)), (Zone::Deck(p), Loc::Deck(p)), (Zone::Discard(p), Loc::Discard(p))]
            {
                assert_eq!(view.size(zone), s.size(at), "{zone:?}");
            }
        }
    }

    /// Dominion2nd p.9: every pile's uppermost discarded card is public.
    #[test]
    fn the_top_of_each_discard_pile() {
        let (mut s, mut rng) = game(4);
        for p in [P0, P1] {
            mv(&mut s, &mut rng, p, Move::Cleanup(HostSet::EMPTY));
        }
        for viewer in [P0, P1] {
            let view = s.observe(viewer);
            for p in [P0, P1] {
                let top = s.zones.own[p.index()].discard_top.map(|k| s.id(k));
                assert!(top.is_some());
                assert_eq!(view.discard_top(p), top);
            }
        }
    }

    /// Dominion2nd p.8: a revealed card is seen by every player. What the marks prove of the other
    /// player's hand and discard pile is in the observation.
    #[test]
    fn the_cards_the_marks_prove_in_the_other_player_s_hand_and_discard_pile() {
        let (mut s, mut rng) = game(5);
        mv(&mut s, &mut rng, P1, Move::RevealHand);
        let view = s.observe(P0);
        for c in all_cards(&s) {
            assert_eq!(view.known(Zone::Hand(P1), c), s.count(Loc::Hand(P1), slot(&s, c)), "{}", c.name());
            assert_eq!(view.unknown(c), s.count(Loc::Deck(P1), slot(&s, c)), "{}: only the deck is unknown", c.name());
        }
        let estate = slot(&s, id::ESTATE);
        mv(&mut s, &mut rng, P1, Move::Gain(estate, crate::turn::GainTo::Discard));
        assert_eq!(s.observe(P0).known(Zone::Discard(P1), id::ESTATE), 1, "a public gain to the pile");
    }

    /// A position the other player revealed and left in place is known to the viewer; one the
    /// other player only looked at is not, though the viewer knows it was looked at.
    #[test]
    fn the_positions_of_the_other_player_s_deck_the_viewer_has_seen() {
        let (mut s, mut rng) = game(6);
        mv(&mut s, &mut rng, P1, Move::RevealInPlace(1));
        mv(&mut s, &mut rng, P1, Move::Look(3));
        let view = s.observe(P0);
        let top = s.known_top(P1, 0).map(|k| s.id(k)).expect("revealed");
        assert_eq!(view.deck_position(P1, 0), Some(Position::Known(top)));
        assert_eq!(view.known(Zone::Deck(P1), top), 1, "only the revealed position");
        for i in 1..3 {
            assert_eq!(view.deck_position(P1, i), Some(Position::Unknown));
            let cell = view.masked.zones.own[P1.index()].deck.cells[s.size(Loc::Deck(P1)) as usize - 1 - i as usize];
            assert!(cell.card().is_some_and(|(_, seen)| seen.by(P1) && !seen.by(P0)), "who looked is public");
        }
    }

    /// Dominion2nd p.8: a card a player looks at is seen by that player alone. Two games that
    /// differ only in the card at a position the other player looked at observe the same.
    #[test]
    fn a_position_only_the_other_player_looked_at_hides_its_card() {
        let mut found = 0;
        for seed in 0..40 {
            let (mut s, mut rng) = game(40 + seed);
            mv(&mut s, &mut rng, P1, Move::Look(1));
            let mut t = s;
            let d = &mut t.zones.own[P1.index()].deck;
            let top = d.len as usize - 1;
            let (k, seen) = d.cells[top].card().expect("looked at");
            let Some((j, _)) = d.pool.iter().find(|&(j, _)| j != k) else { continue };
            d.cells[top] = Cell::known(j, seen);
            d.pool = plus(d.pool.with(j, d.pool.get(j) - 1), k);
            found += 1;
            assert_eq!(t.zones.violation(), None);
            assert_eq!(s.observe(P0), t.observe(P0), "seed {seed}: a card only P1 looked at");
            assert_ne!(s.observe(P1), t.observe(P1), "seed {seed}: the one who looked knows");
        }
        assert!(found >= 10, "{found} games with another kind under the looked-at card");
    }

    /// Dominion2nd p.9: every hand's size is public, its cards are not. The other player's hand
    /// and discard pile count the cards the viewer cannot see.
    #[test]
    fn the_size_of_the_other_player_s_hand_and_discard_pile_counts_their_hidden_cards() {
        let (mut s, mut rng) = game(13);
        discard_unmarked(&mut s, &mut rng, 2);
        let shown = s.kinds.slots().find(|&k| s.count(Loc::Hand(P1), k) > 0).expect("a card in hand");
        mv(&mut s, &mut rng, P1, Move::Reveal(shown));
        let view = s.observe(P0);
        let known = |zone: Zone| all_cards(&s).into_iter().map(|c| view.known(zone, c) as u16).sum::<u16>();
        assert_eq!((view.size(Zone::Hand(P1)), known(Zone::Hand(P1))), (3, 1), "one shown, two hidden");
        assert_eq!((view.size(Zone::Discard(P1)), known(Zone::Discard(P1))), (2, 1), "the top shown");
        assert_eq!(view.size(Zone::Hand(P1)), s.size(Loc::Hand(P1)));
        assert_eq!(view.size(Zone::Discard(P1)), s.size(Loc::Discard(P1)));
    }

    /// Dominion2nd p.7: of the cards discarded at once only the top one is shown, so the cards
    /// the other player is picking stay hidden; their owner sees them, and so does a viewer who
    /// controls the owner's turn (Dominion-Alchemy-Rules p.5).
    #[test]
    fn the_other_player_s_selection_is_hidden_unless_the_viewer_controls_the_turn() {
        let (s, _) = game(14);
        let mut picking = s;
        let k = s.kinds.slots().find(|&k| s.count(Loc::Hand(P1), k) > 0).expect("a card in hand");
        picking.zones.select(Loc::Hand(P1), k);
        assert_eq!(s.observe(P0), picking.observe(P0), "the viewer does not see the pick");
        assert_ne!(s.observe(P1), picking.observe(P1), "the owner sees it");
        let possessed = |mut x: State| {
            x.turn.player = P1;
            x.turn.controller = P0;
            x.turn.kind = TurnKind::Possessed;
            x
        };
        assert_ne!(possessed(s).observe(P0), possessed(picking).observe(P0), "the possessor sees it");
    }

    /// Library's set-aside decision holds the card just drawn, which only its owner saw
    /// (Dominion2nd p.13, p.9). Two games that differ only in which Action P0 drew observe the
    /// same for P1, and differently for P0. The merged tree of pull requests 17 and 18 showed the
    /// card to P1 in the frame stack.
    #[test]
    fn the_card_library_drew_is_hidden_from_the_other_player() {
        the_card_library_drew_is_hidden_from(P0);
    }

    /// The same with the players swapped: P1 draws and P0 is the viewer. A hole in the hiding
    /// or the filling for one viewer is seen only from the other seat.
    #[test]
    fn the_card_library_drew_is_hidden_from_the_other_player_with_the_players_swapped() {
        the_card_library_drew_is_hidden_from(P1);
    }

    /// Two games that differ only in which Action `owner` drew with Library observe the same for
    /// the other player and differently for `owner`.
    fn the_card_library_drew_is_hidden_from(owner: Player) {
        use crate::selfcheck::kit::Game;
        let viewer = owner.other();
        let g = library_turn(owner, &[id::VILLAGE, id::SMITHY]);
        let worlds: Vec<Game> = (0..20)
            .map(|seed| {
                let mut w = g;
                w.rng = Capped::test(seed);
                w.play(id::LIBRARY);
                w
            })
            .collect();
        let drew =
            |c: CardId| *worlds.iter().find(|w| w.count(Loc::Hand(owner), c) == 1).expect("a seed draws it first");
        let (village, smithy) = (drew(id::VILLAGE), drew(id::SMITHY));
        for w in [village, smithy] {
            assert_eq!(w.asks(), Some((owner, crate::decision::Asker::Card(id::LIBRARY), 2)));
        }
        assert_eq!(
            village.s.observe(viewer),
            smithy.s.observe(viewer),
            "P{} did not see which Action was drawn",
            viewer.index()
        );
        assert_ne!(village.s.observe(owner), smithy.s.observe(owner), "P{} drew it", owner.index());
    }

    /// A game at the Action decision of `owner`'s turn, whose hand is Library and four Coppers
    /// and whose deck holds `deck`, the first card first, over cards nobody knows. For P1 the
    /// turn before it is answered with Stop, and P1's first decision (the Treasure phase, since
    /// no Action is in its hand) is put back to the Action phase by `action_phase`.
    fn library_turn(owner: Player, deck: &[CardId]) -> crate::selfcheck::kit::Game {
        use crate::selfcheck::kit::Game;
        let mut g = Game::new(&["Library", "Village", "Smithy"]);
        if owner == P1 {
            g.until(P1, Phase::Treasure);
        }
        let hand = [id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(owner, &hand, &[], deck, &[]);
        g.action_phase();
        g
    }

    /// A small game paused at P0's Library decision: P0 held Library and four Coppers, every card
    /// hidden from P1, over a deck of Village, Smithy, Silver, Estate and Gold in an order nobody
    /// knows. The first seed whose draws reach an Action.
    fn library_paused() -> crate::selfcheck::kit::Game {
        library_paused_by(P0)
    }

    /// The same game paused at `owner`'s Library decision, the other player being the viewer.
    fn library_paused_by(owner: Player) -> crate::selfcheck::kit::Game {
        let g = library_turn(owner, &[id::VILLAGE, id::SMITHY, id::SILVER, id::ESTATE, id::GOLD]);
        (0..40)
            .map(|seed| {
                let mut w = g;
                w.rng = Capped::test(seed);
                w.play(id::LIBRARY);
                w
            })
            .find(|w| w.asks() == Some((owner, crate::decision::Asker::Card(id::LIBRARY), 2)))
            .expect("a seed whose draws reach an Action")
    }

    /// The card a Library decision offers, which is the card its frame holds.
    fn offered_card(s: &State) -> Slot {
        let legal = s.legal();
        let [crate::decision::Choice::Stop, crate::decision::Choice::Card(c)] = legal.as_slice() else {
            panic!("Library offers Stop and the drawn card: {legal:?}")
        };
        s.slot_of(*c).expect("in the game")
    }

    /// Acceptance of the integration unit, item 2: a state sampled from P1's observation at P0's
    /// Library decision observes as the source, holds the same cards, breaks no zone invariant,
    /// offers P0 the same decision with a drawn card that is an Action in P0's hand, and steps
    /// with each of P0's choices.
    #[test]
    fn a_sample_at_the_other_player_s_library_decision_round_trips_and_steps() {
        a_sample_at_library_round_trips_and_steps(P0);
    }

    /// The same with the players swapped: P1 owns the decision and P0, the viewer, samples it.
    /// Every Library test used to have P0 as the owner, and a drawn field left unfilled for the
    /// viewer P0 passed them all.
    #[test]
    fn a_sample_at_the_other_player_s_library_decision_round_trips_and_steps_with_the_players_swapped() {
        a_sample_at_library_round_trips_and_steps(P1);
    }

    fn a_sample_at_library_round_trips_and_steps(owner: Player) {
        let (g, viewer) = (library_paused_by(owner), owner.other());
        let view = g.s.observe(viewer);
        let mut rng = crate::chance::Rng::new(3);
        for _ in 0..2_000 {
            let det = view.determinize(&mut rng);
            assert_eq!(det.observe(viewer), view);
            assert_eq!((det.zones.census(), det.zones.violation()), (g.s.zones.census(), None));
            assert_eq!(det.decision(), g.s.decision());
            let k = offered_card(&det);
            assert!(det.types_of(k).has(Types::ACTION), "{}", det.id(k).name());
            assert!(det.count(Loc::Hand(owner), k) > 0, "the drawn card is in hand");
            for c in det.legal().as_slice() {
                det.clone().step(*c, &mut rng.clone()).expect("each of the owner's choices steps");
            }
        }
    }

    /// `n` choose `k`.
    fn binomial(n: u16, k: u16) -> f64 {
        (0..k).map(|i| f64::from(n - i) / f64::from(i + 1)).product()
    }

    /// Acceptance of the integration unit, item 2: at P0's Library decision, P1 knows that one of
    /// P0's hidden hand cards, the one just drawn, is an Action. Taking the hidden cards as
    /// distinct, every assignment of them to the drawn card, the rest of the hand and the deck in
    /// which the drawn card is an Action is equally likely. So the drawn kind is `A` with the
    /// share of Action cards of kind `A` among the unknown cards, and the rest of the hand is a
    /// uniform draw without replacement from the others (multivariate hypergeometric). Over
    /// 120,000 determinizations every allowed deal appears, no other does, and each count lies
    /// within 5 standard deviations of its expected count.
    #[test]
    fn determinize_deals_the_drawn_card_and_the_hand_uniformly() {
        drawn_card_and_hand_dealt_uniformly(P0);
    }

    /// The same with the players swapped: P1 owns the Library decision and P0 samples it. A
    /// sampler that deals the first allowed kind for one viewer only passed the test above
    /// (the fourth review of pull request 17, plant U1).
    #[test]
    fn determinize_deals_the_drawn_card_and_the_hand_uniformly_with_the_players_swapped() {
        drawn_card_and_hand_dealt_uniformly(P1);
    }

    fn drawn_card_and_hand_dealt_uniformly(owner: Player) {
        let g = library_paused_by(owner);
        let view = g.s.observe(owner.other());
        let (unknown, h) = (view.unknown, view.hidden_hand);
        let action = |k: Slot| g.s.types_of(k).has(Types::ACTION);
        let actions: u16 = unknown.iter().filter(|&(k, _)| action(k)).map(|(_, n)| u16::from(n)).sum();
        let mut expected: BTreeMap<String, f64> = BTreeMap::new();
        for (a, na) in unknown.iter().filter(|&(k, _)| action(k)) {
            let rest = unknown.with(a, na - 1);
            for r in multisets(rest, h - 1) {
                let p = f64::from(na) / f64::from(actions)
                    * r.iter().map(|(k, n)| binomial(rest.get(k).into(), n.into())).product::<f64>()
                    / binomial(rest.total(), h - 1);
                let key = format!("{:?}", (a, plus(r, a), minus(rest, &r)));
                *expected.entry(key).or_insert(0.0) += p;
            }
        }
        assert!((expected.values().sum::<f64>() - 1.0).abs() < 1e-9);
        let n = 120_000u32;
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        let mut rng = crate::chance::Rng::new(0xd1ce ^ owner.index() as u64);
        for _ in 0..n {
            let det = view.determinize(&mut rng);
            let o = &det.zones.own[owner.index()];
            let key = format!("{:?}", (offered_card(&det), minus(o.hand, &o.hand_seen), o.deck.pool));
            assert!(expected.contains_key(&key), "a deal the observation does not allow: {key}");
            *seen.entry(key).or_default() += 1;
        }
        println!("library deals: {} allowed, {} seen over {n} determinizations", expected.len(), seen.len());
        assert!(expected.len() >= 10, "{} deals: the game is too small to test", expected.len());
        for (key, p) in &expected {
            let count = seen.get(key).copied().unwrap_or(0) as f64;
            let (mean, sd) = (n as f64 * p, (n as f64 * p * (1.0 - p)).sqrt());
            assert!((count - mean).abs() <= 5.0 * sd, "deal {key}: {count} times, expected {mean:.1} sd {sd:.1}");
        }
    }

    /// P0 plays Militia; P1 holds a Moat, so P1's reaction window asks. The window exists only
    /// because P1's hand holds a Reaction, so every sample of P0's observation must hold one, or
    /// P1 would have no legal choice. Rejection keeps the samples uniform: of P1's ten unknown
    /// cards, two Moats among them and five in hand, the share of samples with both Moats in
    /// hand is C(8,3) / (C(2,1) C(8,4) + C(8,3)) = 56 / 196, within 5 standard deviations over
    /// 40,000 samples.
    #[test]
    fn a_sample_at_the_other_player_s_reaction_window_holds_a_reaction() {
        use crate::selfcheck::kit::Game;
        let mut g = Game::new(&["Militia", "Moat"]);
        g.arrange(
            P1,
            &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[],
            &[id::MOAT, id::ESTATE, id::ESTATE, id::ESTATE, id::SILVER],
            &[],
        );
        g.arrange(P0, &[id::MILITIA, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::MILITIA);
        assert_eq!(g.asks(), Some((P1, crate::decision::Asker::Turn(Phase::Action), 1)));
        let view = g.s.observe(P0);
        assert_eq!((view.hidden_hand, view.unknown.total()), (5, 10));
        let moat = slot(&g.s, id::MOAT);
        let (n, mut both) = (40_000u32, 0u32);
        let mut rng = crate::chance::Rng::new(0xa5);
        for _ in 0..n {
            let det = view.determinize(&mut rng);
            let held = det.count(Loc::Hand(P1), moat);
            assert!(held >= 1 && !det.legal().is_empty(), "a sample with no Moat in hand: {held}");
            both += u32::from(held == 2);
        }
        let p = 56.0 / 196.0;
        let (mean, sd) = (f64::from(n) * p, (f64::from(n) * p * (1.0 - p)).sqrt());
        println!("reaction window: {both} of {n} samples hold both Moats, expected {mean:.1} sd {sd:.1}");
        assert!(
            (f64::from(both) - mean).abs() <= 5.0 * sd,
            "{both} samples with both Moats, expected {mean:.0} sd {sd:.0}"
        );
    }

    /// A viewer who controls P0's turn sees the card Library drew; a sample keeps it.
    #[test]
    fn the_possessor_sees_the_card_library_drew() {
        let mut g = library_paused();
        g.s.turn.controller = P1;
        g.s.turn.kind = TurnKind::Possessed;
        let view = g.s.observe(P1);
        let det = view.determinize(&mut crate::chance::Rng::new(5));
        assert_eq!(offered_card(&det), offered_card(&g.s));
        assert_eq!(det.zones.own[P0.index()].hand, g.s.zones.own[P0.index()].hand);
    }

    /// A drawn card whose deck position the viewer saw. P1 puts a Village on its deck, shown to
    /// both on the way (a gain and a shown topdeck), and its Library draws that Village first.
    /// P0 knows the card the frame holds: the observation keeps it, and every sample of it
    /// holds that Village, which P0 knows is in P1's hand.
    #[test]
    fn a_drawn_card_whose_deck_position_the_viewer_saw_is_kept() {
        let mut g = library_turn(P1, &[id::COPPER; 6]);
        let village = g.slot(id::VILLAGE);
        for m in [Move::Gain(village, crate::turn::GainTo::Hand), Move::RevealTopdeck(village)] {
            g.s.zones.apply(&g.s.kinds, P1, P1, m, &mut g.rng);
        }
        g.play(id::LIBRARY);
        assert_eq!(g.asks(), Some((P1, crate::decision::Asker::Card(id::LIBRARY), 2)));
        assert_eq!(offered_card(&g.s), village);
        let view = g.s.observe(P0);
        assert_eq!(view.known(Zone::Hand(P1), id::VILLAGE), 1);
        let mut rng = crate::chance::Rng::new(4);
        for _ in 0..200 {
            let det = view.determinize(&mut rng);
            assert_eq!(det.observe(P0), view);
            assert_eq!(offered_card(&det), village, "the sample's frame holds the Village P0 saw");
        }
        let unseen = library_paused_by(P1);
        assert_ne!(unseen.s.observe(P0).public().stack, unseen.s.stack, "a card P0 did not see stays hidden");
    }

    /// The two marks of the forced-decision rule (`Turn::returned`, `Turn::return_first`) follow
    /// from which decisions were returned, which both players see (the decision is public,
    /// Q-0012): each is in both players' observations, and a sample keeps it.
    #[test]
    fn the_marks_of_the_forced_decision_rule_are_public_and_kept_by_a_sample() {
        let (s, _) = game(15);
        for (returned, return_first) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut t = s;
            (t.turn.returned, t.turn.return_first) = (returned, return_first);
            for viewer in [P0, P1] {
                let view = t.observe(viewer);
                assert_eq!((view.public().turn.returned, view.public().turn.return_first), (returned, return_first));
                let det = view.determinize(&mut crate::chance::Rng::new(1));
                assert_eq!((det.turn.returned, det.turn.return_first), (returned, return_first));
            }
        }
        let mut t = s;
        t.turn.returned = !s.turn.returned;
        assert_ne!(t.observe(P1), s.observe(P1), "returned");
        let mut t = s;
        t.turn.return_first = !s.turn.return_first;
        assert_ne!(t.observe(P1), s.observe(P1), "return_first");
    }

    /// While P0 picks the cards Militia makes it discard, P1's observation has no selection and
    /// neither has a sample of it, which steps through the rest of the pick; P0's own sample, and
    /// one by a viewer who controls P0's turn, keep the selection.
    #[test]
    fn a_sample_of_another_player_s_selection_in_progress_starts_it_again() {
        use crate::selfcheck::kit::Game;
        let mut g = Game::new(&["Militia"]);
        g.arrange(P0, &[id::COPPER, id::COPPER, id::ESTATE, id::SILVER, id::DUCHY], &[], &[], &[]);
        let k = g.slot(id::COPPER);
        g.s.zones.select(Loc::Hand(P0), k);
        for viewer in [P0, P1] {
            let det = g.s.observe(viewer).determinize(&mut crate::chance::Rng::new(9));
            let kept = if viewer == P0 { 1 } else { 0 };
            assert_eq!(det.zones.selected(P0).get(k), kept, "P{}", viewer.index());
            assert_eq!(det.zones.violation(), None);
        }
        let mut possessed = g.s;
        possessed.turn.controller = P1;
        possessed.turn.kind = TurnKind::Possessed;
        let det = possessed.observe(P1).determinize(&mut crate::chance::Rng::new(9));
        assert_eq!(det.zones.selected(P0).get(k), 1, "the possessor sees the pick");
        let mut m = Game::new(&["Militia"]);
        m.arrange(P1, &[id::COPPER, id::COPPER, id::ESTATE, id::SILVER, id::DUCHY], &[], &[], &[]);
        m.arrange(P0, &[id::MILITIA], &[], &[], &[]);
        m.action_phase();
        m.play(id::MILITIA);
        assert_eq!(m.asks().map(|a| a.0), Some(P1));
        m.step(m.legal()[0]);
        assert_eq!(m.s.zones.selected(P1).total(), 1, "one card picked of two");
        let view = m.s.observe(P0);
        let mut rng = crate::chance::Rng::new(4);
        for _ in 0..200 {
            let mut det = view.determinize(&mut rng);
            assert_eq!(det.zones.selected(P1).total(), 0);
            assert_eq!(det.observe(P0), view);
            while det.decision().is_some_and(|d| d.actor == P1) {
                let c = det.legal().as_slice()[0];
                det.step(c, &mut rng).expect("the pick goes on");
            }
            assert_eq!(det.size(Loc::Hand(P1)), 3, "the sample's pick discards down to three");
        }
    }

    /// The order of play is observed as the order alone, not by the indices of the records: a
    /// Copper that left play before three cards of the Reckless pile were played, or between them,
    /// leaves the records at other indices.
    #[test]
    fn the_order_of_play_is_observed_and_not_the_indices() {
        use crate::selfcheck::kit::{id, Game};
        let world = |before: usize| {
            let mut g = Game::traits(&["Settlers"], &[], &[("Reckless", "Settlers")]);
            let plays = [id::SETTLERS, id::BUSTLING_VILLAGE, id::SETTLERS];
            g.arrange(P0, &[id::COPPER, plays[0], plays[1], plays[2]], &[id::SILVER; 6], &[], &[]);
            let kinds = g.s.kinds;
            let (copper, plays) = (g.slot(id::COPPER), plays.map(|c| g.slot(c)));
            let enter = |g: &mut Game, k| {
                g.s.zones.enter_play(&kinds, P0, k, Loc::Hand(P0), HostSet::EMPTY, &mut g.rng).expect("room")
            };
            let gone = enter(&mut g, copper);
            for (i, k) in plays.into_iter().enumerate() {
                if i == before {
                    g.s.zones.apply(&kinds, P0, P0, Move::LeavePlay(gone, Loc::Trash), &mut g.rng);
                }
                enter(&mut g, k);
            }
            g.s
        };
        let (a, b) = (world(0), world(2));
        assert_ne!(a.zones, b.zones, "the records sit at other indices");
        for viewer in [P0, P1] {
            assert_eq!(a.observe(viewer), b.observe(viewer));
        }
    }

    /// Dominion2nd p.9: the Supply, the trash, the cards in play and the cards set aside face up
    /// are public.
    #[test]
    fn the_public_zones_in_full() {
        let (mut s, mut rng) = game(7);
        let hand: Vec<Slot> = s.kinds.slots().filter(|&k| s.count(Loc::Hand(P1), k) > 0).collect();
        mv(&mut s, &mut rng, P1, Move::Trash(hand[0], Loc::Hand(P1)));
        if let Some(&k) = hand.get(1) {
            mv(&mut s, &mut rng, P1, Move::SetAside(k));
        }
        let kinds = s.kinds;
        let first = s.kinds.slots().find(|&k| s.count(Loc::Hand(P1), k) > 0).expect("a card left");
        s.zones.enter_play(&kinds, P1, first, Loc::Hand(P1), HostSet::EMPTY, &mut rng).expect("room in play");
        let view = s.observe(P0);
        for c in all_cards(&s) {
            let k = slot(&s, c);
            for (zone, at) in [
                (Zone::Supply, Loc::Supply),
                (Zone::Trash, Loc::Trash),
                (Zone::InPlay(P1), Loc::InPlay(P1)),
                (Zone::Aside(P1), Loc::Aside(P1)),
                (Zone::Tavern(P1), Loc::Tavern(P1)),
            ] {
                assert_eq!(view.known(zone, c), s.count(at, k), "{zone:?} {}", c.name());
            }
        }
        assert_eq!(view.size(Zone::Trash), 1);
        assert_eq!(view.size(Zone::InPlay(P1)), 1);
    }

    /// The turn, its phase and counters, tokens, the extra turns queued, the pending effects,
    /// the landscapes, the Boon and Hex piles and the rules are public.
    /// What a player observes of the in-play records is a function of the records in play now:
    /// free records with other generations and stale fields, and the same records played in
    /// another order, so that they sit at other indices, observe alike for both viewers.
    #[test]
    fn the_records_in_play_are_observed_as_they_are_now_and_not_as_they_came() {
        let (s, mut rng) = game(7);
        let kinds = s.kinds;
        let hand: Vec<Slot> = s.kinds.slots().filter(|&k| s.count(Loc::Hand(P0), k) > 0).collect();
        let (x, y) = (hand[0], *hand.last().expect("a hand"));
        let play = |order: [Slot; 2], rng: &mut Capped| {
            let mut t = s;
            for k in order {
                t.zones.enter_play(&kinds, P0, k, Loc::Hand(P0), HostSet::EMPTY, rng).expect("room in play");
            }
            t
        };
        let in_order = play([x, y], &mut rng);
        let mut scribbled = in_order;
        scribbled.zones.scribble_free_records();
        assert_ne!(scribbled, in_order);
        assert_ne!(x, y, "a hand of two kinds");
        let reversed = play([y, x], &mut rng);
        assert_ne!(reversed.zones, in_order.zones, "the records sit at other indices");
        for viewer in [P0, P1] {
            assert_eq!(scribbled.observe(viewer), in_order.observe(viewer), "free records, viewer {viewer:?}");
            assert_eq!(reversed.observe(viewer), in_order.observe(viewer), "another order, viewer {viewer:?}");
        }
    }

    /// Two records of one kind, told apart only by a link: in one world the first is kept by a
    /// third record (`Zones::keep`), in the other the second. The worlds observe alike: the
    /// order comes from the link, which only the refinement of `Zones::canonical_records`
    /// reads, and not from the index.
    #[test]
    fn records_told_apart_only_by_a_link_observe_alike_wherever_they_sit() {
        let (s, mut rng) = game(7);
        let kinds = s.kinds;
        let in_hand = |k: Slot| s.count(Loc::Hand(P0), k);
        let x = s.kinds.slots().find(|&k| in_hand(k) >= 2).expect("two of a kind in hand");
        let y = s.kinds.slots().filter(|&k| k != x && in_hand(k) > 0).last().unwrap_or(x);
        let world = |kept: usize, rng: &mut Capped| {
            let mut t = s;
            let r: Vec<PlayRef> = [x, x, y]
                .iter()
                .map(|&k| t.zones.enter_play(&kinds, P0, k, Loc::Hand(P0), HostSet::EMPTY, rng).expect("room"))
                .collect();
            t.zones.keep(r[kept], r[2]);
            assert!(t.zones.has_links());
            t
        };
        let (a, b) = (world(0, &mut rng), world(1, &mut rng));
        assert_ne!(a.zones, b.zones, "the kept record sits at another index");
        for viewer in [P0, P1] {
            assert_eq!(a.observe(viewer), b.observe(viewer), "viewer {viewer:?}");
        }
    }

    /// Without links the fast path of `Zones::canonical_records` (no refinement) gives what the
    /// slow path gives, on every decision of random games over the whole pool.
    #[test]
    fn the_fast_and_the_slow_path_of_the_canonical_records_agree() {
        let mut rng = crate::chance::Rng::new(20261218);
        let (mut without, mut with) = (0u32, 0u32);
        for _ in 0..60 {
            let k = crate::selfcheck::random_kingdom(&mut rng);
            let mut chance = Capped::test(rng.next_u64());
            let mut s = k.start(Rules { auto_single: false }, &mut chance).expect("setup");
            for _ in 0..600 {
                if s.decision().is_none() {
                    break;
                }
                if s.zones.has_links() {
                    with += 1;
                } else {
                    without += 1;
                    for v in [P0, P1] {
                        let (fast, slow) = (s.observe_by(v, false), s.observe_by(v, true));
                        assert!(fast == slow, "the paths differ at turn {}, viewer {v:?}", s.turn.number);
                    }
                }
                let legal = s.legal();
                let legal = legal.as_slice();
                let c = legal[rng.below(legal.len() as u32) as usize];
                s.step(c, &mut chance).expect("a legal choice");
            }
        }
        assert!(without > 10_000 && with > 0, "states without links {without}, with {with}");
    }

    #[test]
    fn the_turn_its_counters_tokens_and_the_extra_turns_queued() {
        let (mut s, _) = game(8);
        s.turn.coins = 3;
        s.turn.buys = 2;
        s.tokens[P1.index()].vp = 4;
        s.extra.queue.push(crate::turn::ExtraTurn { player: P1, kind: TurnKind::Outpost });
        let view = s.observe(P0);
        let public = view.public();
        assert_eq!(
            (public.turn, public.extra, public.tokens, public.pending, public.landscapes, public.fate, public.rules),
            (s.turn, s.extra, s.tokens, s.pending, s.landscapes, s.fate, s.rules)
        );
        assert_eq!((view.phase(), view.turn_player(), view.turn_number()), (s.turn.phase, P0, 1));
    }

    /// Both players see who decides and the kind of decision; only its actor sees the legal
    /// choices, and they are the real ones.
    #[test]
    fn the_decision_for_both_and_its_legal_choices_for_its_actor() {
        let (s, _) = game(9);
        let d = s.decision().expect("P0 decides");
        assert_eq!(d.actor, P0);
        for viewer in [P0, P1] {
            assert_eq!(s.observe(viewer).decision(), Some(d));
        }
        assert_eq!(s.observe(P0).legal(), Some(s.legal()));
        assert_eq!(s.observe(P1).legal(), None);
    }

    #[test]
    fn the_result_once_the_game_is_over() {
        let (mut s, _) = game(10);
        let r = crate::turn::score(&s);
        s.result = Some(r);
        assert_eq!(s.observe(P1).result(), Some(r));
        assert_eq!(s.observe(P1).decision(), None);
    }

    /// Dominion-Alchemy-Rules p.5: during a possessed turn the possessor is shown everything of
    /// the possessed player, hand included.
    #[test]
    fn the_possessor_sees_the_possessed_player_s_hand() {
        let (mut s, _) = game(11);
        s.turn.player = P1;
        s.turn.controller = P0;
        s.turn.kind = TurnKind::Possessed;
        let view = s.observe(P0);
        for c in all_cards(&s) {
            assert_eq!(view.known(Zone::Hand(P1), c), s.count(Loc::Hand(P1), slot(&s, c)), "{}", c.name());
        }
        assert_eq!(view.hidden_hand, 0);
        s.turn.kind = TurnKind::Normal;
        s.turn.controller = P1;
        assert_eq!(s.observe(P0).hidden_hand, 5, "not in an ordinary turn");
    }

    /// A position a shuffle fixed is seen by nobody: unknown to the other player and to its owner,
    /// whose observation still counts its card in the deck's contents. Two games that differ only
    /// in which cards the shuffle fixed there observe the same, for both players.
    #[test]
    fn a_position_a_shuffle_fixed_is_unknown_to_both_players() {
        let (mut s, mut rng) = game(12);
        for p in [P0, P1] {
            mv(&mut s, &mut rng, p, Move::Cleanup(HostSet::EMPTY));
            for _ in 0..3 {
                mv(&mut s, &mut rng, p, Move::Draw);
            }
        }
        let fixed_by = |seed: u64| {
            let mut t = s;
            let mut r = Capped::test(seed);
            for p in [P0, P1] {
                mv(&mut t, &mut r, p, Move::Shuffle);
            }
            t
        };
        let a = fixed_by(100);
        let b = (101..200)
            .map(fixed_by)
            .find(|b| b.zones.own != a.zones.own)
            .expect("another order of the fixed positions");
        for p in [P0, P1] {
            for viewer in [P0, P1] {
                let view = a.observe(viewer);
                for i in 0..2 {
                    assert_eq!(
                        view.deck_position(p, i),
                        Some(Position::Unknown),
                        "P{} position {i} to P{}",
                        p.index(),
                        viewer.index()
                    );
                }
            }
        }
        for viewer in [P0, P1] {
            assert_eq!(a.observe(viewer), b.observe(viewer), "P{}", viewer.index());
            for c in all_cards(&a) {
                assert_eq!(a.observe(viewer).known(Zone::Deck(viewer), c), a.count(Loc::Deck(viewer), slot(&a, c)));
            }
        }
    }

    /// Two states the viewer cannot tell apart observe the same; once the other player shows the
    /// hand, or plays a card, the observations differ.
    #[test]
    fn the_observation_changes_when_the_viewer_learns_something() {
        let mut found = 0;
        for seed in 0..40 {
            let (s, mut rng) = game(20 + seed);
            let Some(t) = traded(&s, P1) else { continue };
            found += 1;
            assert_eq!(s.observe(P0), t.observe(P0), "seed {seed}: a hidden trade");
            assert_ne!(s.observe(P1), t.observe(P1), "seed {seed}: the owner knows the hand");
            let (mut s2, mut t2) = (s, t);
            mv(&mut s2, &mut rng.clone(), P1, Move::RevealHand);
            mv(&mut t2, &mut rng.clone(), P1, Move::RevealHand);
            assert_ne!(s2.observe(P0), t2.observe(P0), "seed {seed}: a revealed hand");
            let differ =
                s.kinds.slots().find(|&k| s.count(Loc::Hand(P1), k) != t.count(Loc::Hand(P1), k)).expect("a trade");
            let (mut s3, mut t3) = (s, t);
            let (in_s, in_t) = (s.count(Loc::Hand(P1), differ) > 0, t.count(Loc::Hand(P1), differ) > 0);
            let kinds = s.kinds;
            let other = |x: &State| x.kinds.slots().find(|&k| x.count(Loc::Hand(P1), k) > 0).expect("a card");
            let (ks, kt) = (if in_s { differ } else { other(&s) }, if in_t { differ } else { other(&t) });
            if ks != kt {
                s3.zones.enter_play(&kinds, P1, ks, Loc::Hand(P1), HostSet::EMPTY, &mut rng).expect("room");
                t3.zones.enter_play(&kinds, P1, kt, Loc::Hand(P1), HostSet::EMPTY, &mut rng).expect("room");
                assert_ne!(s3.observe(P0), t3.observe(P0), "seed {seed}: different cards played");
            }
        }
        assert!(found >= 20, "{found} states with a hidden trade");
    }

    /// The multiset permutations of `c`, as sequences of slots.
    fn arrangements(c: Counts) -> Vec<Vec<Slot>> {
        if c.total() == 0 {
            return vec![Vec::new()];
        }
        let mut out = Vec::new();
        for (k, _) in c.iter() {
            for mut rest in arrangements(c.with(k, c.get(k) - 1)) {
                rest.insert(0, k);
                out.push(rest);
            }
        }
        out
    }

    /// One deal of the hidden places, as `determinize` fills them: the other player's hand, their
    /// discard pile, their unseen deck positions from the top down, their deck's pool, and the
    /// viewer's own unseen positions from the top down.
    type Deal = (Counts, Counts, Vec<Slot>, Counts, Vec<Slot>);

    fn deal_of(s: &State, view: &Observation) -> Deal {
        let (v, o) = (view.viewer, view.viewer.other());
        let unseen = |p: Player| -> Vec<Slot> {
            let d = &s.zones.own[p.index()].deck;
            d.cells[..d.len as usize]
                .iter()
                .rev()
                .filter_map(|c| c.card().filter(|(_, seen)| !seen.by(v)).map(|(k, _)| k))
                .collect()
        };
        let own = &s.zones.own[o.index()];
        (own.hand, own.discard, unseen(o), own.deck.pool, unseen(v))
    }

    /// The deals an observation allows, each with its probability when the hidden cards, taken
    /// as distinct, are dealt in a uniformly random order: every arrangement of the multiset
    /// counted once, since each stands for the same number of orders of the distinct cards.
    fn allowed(view: &Observation) -> BTreeMap<String, f64> {
        let o = view.viewer.other();
        let masked = &view.masked.zones.own[o.index()];
        let positions = |p: Player| {
            let d = &view.masked.zones.own[p.index()].deck;
            d.cells[..d.len as usize].iter().filter(|c| c.card().is_some_and(|(_, seen)| !seen.by(view.viewer))).count()
        };
        let (h, d, f) = (view.hidden_hand as usize, view.hidden_discard as usize, positions(o));
        let others = arrangements(view.unknown);
        let owns = arrangements(view.own_unseen);
        assert_eq!(owns[0].len(), positions(view.viewer));
        let total = (others.len() * owns.len()) as f64;
        let mut out = BTreeMap::new();
        for seq in &others {
            let add = |base: Counts, part: &[Slot]| part.iter().fold(base, |c, &k| plus(c, k));
            let deal_head =
                (add(masked.hand, &seq[..h]), add(masked.discard, &seq[h..h + d]), seq[h + d..h + d + f].to_vec());
            let pool = add(Counts::default(), &seq[h + d + f..]);
            for own in &owns {
                let key = format!("{:?}", (deal_head.0, deal_head.1, &deal_head.2, pool, own));
                *out.entry(key).or_insert(0.0) += 1.0 / total;
            }
        }
        out
    }

    /// `n` cards of P1's hand that no mark proves, discarded at once: only the top is shown.
    fn discard_unmarked(s: &mut State, rng: &mut Capped, n: usize) {
        for _ in 0..n {
            let free = |k: Slot| s.count(Loc::Hand(P1), k) - s.zones.own[P1.index()].hand_seen.get(k);
            let k = s.kinds.slots().filter(|&k| free(k) > s.zones.selected(P1).get(k)).last();
            s.zones.select(Loc::Hand(P1), k.expect("a card to pick"));
        }
        mv(s, rng, P1, Move::DiscardMany(Loc::Hand(P1)));
    }

    /// A small game in which every kind of hidden place holds cards, next to the places the
    /// viewer knows: the other player's hand holds a card a mark proves and hidden cards, their
    /// discard pile hidden cards under a public top, their deck a position both players have
    /// seen, a position a shuffle fixed and a pool; the viewer's own deck two positions a
    /// shuffle fixed.
    fn small_game() -> State {
        let mut rng = Capped::test(0x5eed);
        let mut s =
            Kingdom::from_names(&[], &[]).expect("base piles").start(Rules::default(), &mut rng).expect("setup");
        discard_unmarked(&mut s, &mut rng, 3);
        for _ in 0..3 {
            mv(&mut s, &mut rng, P1, Move::Draw);
        }
        mv(&mut s, &mut rng, P1, Move::Shuffle);
        mv(&mut s, &mut rng, P1, Move::RevealInPlace(1));
        discard_unmarked(&mut s, &mut rng, 2);
        let shown = s.kinds.slots().find(|&k| s.count(Loc::Hand(P1), k) > 0).expect("a card in hand");
        mv(&mut s, &mut rng, P1, Move::Reveal(shown));
        mv(&mut s, &mut rng, P0, Move::Cleanup(HostSet::EMPTY));
        for _ in 0..3 {
            mv(&mut s, &mut rng, P0, Move::Draw);
        }
        mv(&mut s, &mut rng, P0, Move::Shuffle);
        s
    }

    /// The cells of `p`'s deck that `viewer` has seen, with their index.
    fn seen_cells(s: &State, p: Player, viewer: Player) -> Vec<(usize, Cell)> {
        let d = &s.zones.own[p.index()].deck;
        (0..d.len as usize)
            .map(|ix| (ix, d.cells[ix]))
            .filter(|(_, c)| c.card().is_some_and(|(_, seen)| seen.by(viewer)))
            .collect()
    }

    /// Acceptance 5. The observation of P0 in `small_game` allows the deals `allowed` lists. Over
    /// 120,000 determinizations from fixed seeds, every allowed deal appears, no other deal
    /// appears, and each deal's count lies within 5 standard deviations of its expected count
    /// (binomial). Under the normal approximation one count leaves its band with probability
    /// 5.7e-7, so a correct sampler fails this test with probability below 5.7e-7 times the
    /// number of deals (printed), from the seed alone.
    #[test]
    fn determinize_deals_every_consistent_assignment_uniformly() {
        let s = small_game();
        let view = s.observe(P0);
        assert!(view.hidden_hand > 0 && view.hidden_discard > 0 && view.own_unseen.total() == 2);
        assert!(!seen_cells(&s, P1, P0).is_empty() && s.zones.own[P1.index()].hand_seen.total() > 0);
        let expected = allowed(&view);
        let n = 120_000u32;
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        let mut rng = crate::chance::Rng::new(0xd1ce);
        for _ in 0..n {
            let det = view.determinize(&mut rng);
            let key = format!("{:?}", deal_of(&det, &view));
            assert!(expected.contains_key(&key), "a deal the observation does not allow: {key}");
            *seen.entry(key).or_default() += 1;
        }
        println!("uniform deals: {} allowed, {} seen over {n} determinizations", expected.len(), seen.len());
        assert!(expected.len() >= 10, "{} deals: the game is too small to test", expected.len());
        for (key, p) in &expected {
            let count = seen.get(key).copied().unwrap_or(0) as f64;
            let (mean, sd) = (n as f64 * p, (n as f64 * p * (1.0 - p)).sqrt());
            assert!(count > 0.0, "deal never seen: {key}");
            assert!((count - mean).abs() <= 5.0 * sd, "deal {key}: {count} times, expected {mean:.1} sd {sd:.1}");
        }
    }

    /// Every sub-multiset of `from` with `n` cards.
    fn multisets(from: Counts, n: u16) -> Vec<Counts> {
        let Some((k, have)) = from.iter().next() else {
            return if n == 0 { vec![Counts::default()] } else { Vec::new() };
        };
        let rest = from.with(k, 0);
        (0..=n.min(have as u16))
            .flat_map(|x| multisets(rest, n - x).into_iter().map(move |m| m.with(k, x as u8)))
            .collect()
    }

    /// Every sequence of `n` kinds out of `kinds`.
    fn sequences(kinds: &[Slot], n: usize) -> Vec<Vec<Slot>> {
        (0..n).fold(vec![Vec::new()], |out, _| {
            out.iter().flat_map(|seq| kinds.iter().map(move |&k| [seq.as_slice(), &[k]].concat())).collect()
        })
    }

    /// The distinct orders of a multiset: n! over the product of each kind's count factorial.
    fn orderings(c: &Counts) -> f64 {
        let fact = |n: u16| (1..=n).map(f64::from).product::<f64>();
        c.iter().fold(fact(c.total()), |acc, (_, n)| acc / fact(n.into()))
    }

    /// The deals `allowed` derives from the observation's fields are exactly the completions of
    /// the real state that observe the same, found by building every candidate state from the
    /// real one; and each deal's probability is the share of the orders of the hidden cards that
    /// make it. An oracle for the uniformity test that does not read `unknown`, `hidden_hand` or
    /// `hidden_discard`.
    #[test]
    fn the_deals_allowed_are_the_completions_that_observe_the_same() {
        let s = small_game();
        let view = s.observe(P0);
        let unseen = |p: Player| -> Vec<usize> {
            let d = &s.zones.own[p.index()].deck;
            (0..d.len as usize).filter(|&ix| d.cells[ix].card().is_some_and(|(_, seen)| !seen.by(P0))).collect()
        };
        let (theirs, mine) = (unseen(P1), unseen(P0));
        let kind_at = |p: Player, ix: usize| s.zones.own[p.index()].deck.cells[ix].card().expect("a fixed position");
        let o = &s.zones.own[P1.index()];
        let (hand, discard) = (minus(o.hand, &o.hand_seen), minus(o.discard, &o.discard_seen));
        let cards = theirs.iter().fold(sum(sum(hand, &discard), &o.deck.pool), |c, &ix| plus(c, kind_at(P1, ix).0));
        let own = mine.iter().fold(Counts::default(), |c, &ix| plus(c, kind_at(P0, ix).0));
        let kinds: Vec<Slot> = s.kinds.slots().collect();
        let mut found = BTreeMap::new();
        for h in multisets(cards, hand.total()) {
            let after_hand = minus(cards, &h);
            for d in multisets(after_hand, discard.total()) {
                let rest = minus(after_hand, &d);
                for cells in sequences(&kinds, theirs.len()) {
                    let need = cells.iter().fold(Counts::default(), |c, &k| plus(c, k));
                    if kinds.iter().any(|&k| need.get(k) > rest.get(k)) {
                        continue;
                    }
                    let pool = minus(rest, &need);
                    for own_cells in sequences(&kinds, mine.len()) {
                        let mut t = s;
                        let to = &mut t.zones.own[P1.index()];
                        (to.hand, to.discard, to.deck.pool) = (sum(to.hand_seen, &h), sum(to.discard_seen, &d), pool);
                        for (p, at, ks) in [(P1, &theirs, &cells), (P0, &mine, &own_cells)] {
                            for (&ix, &k) in at.iter().zip(ks) {
                                t.zones.own[p.index()].deck.cells[ix] = Cell::known(k, kind_at(p, ix).1);
                            }
                        }
                        if t.zones.violation().is_some()
                            || t.zones.census() != s.zones.census()
                            || t.observe(P0) != view
                        {
                            continue;
                        }
                        let p = orderings(&h) * orderings(&d) * orderings(&pool) / orderings(&cards) / orderings(&own);
                        found.insert(format!("{:?}", deal_of(&t, &view)), p);
                    }
                }
            }
        }
        let expected = allowed(&view);
        assert_eq!(found.keys().collect::<Vec<_>>(), expected.keys().collect::<Vec<_>>());
        for (key, p) in &found {
            assert!((p - expected[key]).abs() < 1e-12, "{key}: {p} built, {} derived", expected[key]);
        }
    }

    /// `small_game` made P1's possessed turn, with P0 its controller, paused at P1's Treasure
    /// decision, which P0 answers.
    fn small_possessed_game() -> State {
        let mut s = small_game();
        (s.turn.kind, s.turn.player, s.turn.controller) = (TurnKind::Possessed, P1, P0);
        s.stack.pop();
        let treasures = crate::turn::Treasures { player: P1 };
        s.stack.push(crate::frame::Frame::Engine(crate::turn::EngineFrame::Treasures(treasures)));
        s
    }

    /// Uniformity in a possessed turn, enumerated by hand. P0 controls P1's turn, so P0 sees P1's
    /// whole hand (Dominion-Alchemy-Rules p.5); the hidden places are P1's discard pile under its
    /// top, P1's deck positions P0 has not seen and its pool, and P0's own positions a shuffle
    /// fixed. Every completion of the real state over those places is built and kept when P0
    /// observes it as the real state; each kept deal's probability is its share of the orders
    /// of the hidden cards. Those deals are the ones `allowed` derives from the observation, and
    /// over 120,000 determinizations each appears within 5 standard deviations of its expected
    /// count, and no other appears.
    #[test]
    fn determinize_in_a_possessed_turn_deals_every_consistent_assignment_uniformly() {
        let s = small_possessed_game();
        assert_eq!(s.decision().map(|d| (d.actor, d.subject)), Some((P0, P1)));
        let view = s.observe(P0);
        let o = &s.zones.own[P1.index()];
        assert_eq!((view.hidden_hand, view.masked.zones.own[P1.index()].hand), (0, o.hand), "P0 sees P1's hand");
        assert!(view.hidden_discard > 0 && view.own_unseen.total() == 2);
        let unseen = |p: Player| -> Vec<usize> {
            let d = &s.zones.own[p.index()].deck;
            (0..d.len as usize).filter(|&ix| d.cells[ix].card().is_some_and(|(_, seen)| !seen.by(P0))).collect()
        };
        let (theirs, mine) = (unseen(P1), unseen(P0));
        let kind_at = |p: Player, ix: usize| s.zones.own[p.index()].deck.cells[ix].card().expect("a fixed position");
        let discard = minus(o.discard, &o.discard_seen);
        let cards = theirs.iter().fold(sum(discard, &o.deck.pool), |c, &ix| plus(c, kind_at(P1, ix).0));
        let own = mine.iter().fold(Counts::default(), |c, &ix| plus(c, kind_at(P0, ix).0));
        let kinds: Vec<Slot> = s.kinds.slots().collect();
        let mut built = BTreeMap::new();
        for d in multisets(cards, discard.total()) {
            let rest = minus(cards, &d);
            for cells in sequences(&kinds, theirs.len()) {
                let need = cells.iter().fold(Counts::default(), |c, &k| plus(c, k));
                if kinds.iter().any(|&k| need.get(k) > rest.get(k)) {
                    continue;
                }
                let pool = minus(rest, &need);
                for own_cells in sequences(&kinds, mine.len()) {
                    let mut t = s;
                    let to = &mut t.zones.own[P1.index()];
                    (to.discard, to.deck.pool) = (sum(to.discard_seen, &d), pool);
                    for (p, at, ks) in [(P1, &theirs, &cells), (P0, &mine, &own_cells)] {
                        for (&ix, &k) in at.iter().zip(ks) {
                            t.zones.own[p.index()].deck.cells[ix] = Cell::known(k, kind_at(p, ix).1);
                        }
                    }
                    if t.zones.violation().is_some() || t.zones.census() != s.zones.census() || t.observe(P0) != view {
                        continue;
                    }
                    let p = orderings(&d) * orderings(&pool) / orderings(&cards) / orderings(&own);
                    built.insert(format!("{:?}", deal_of(&t, &view)), p);
                }
            }
        }
        let expected = allowed(&view);
        assert_eq!(built.keys().collect::<Vec<_>>(), expected.keys().collect::<Vec<_>>());
        for (key, p) in &built {
            assert!((p - expected[key]).abs() < 1e-12, "{key}: {p} built, {} derived", expected[key]);
        }
        let n = 120_000u32;
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        let mut rng = crate::chance::Rng::new(0x9055);
        for _ in 0..n {
            let det = view.determinize(&mut rng);
            assert_eq!(det.legal(), s.legal(), "the possessor's choices");
            let key = format!("{:?}", deal_of(&det, &view));
            assert!(built.contains_key(&key), "a deal the observation does not allow: {key}");
            *seen.entry(key).or_default() += 1;
        }
        println!("possessed deals: {} allowed, {} seen over {n} determinizations", built.len(), seen.len());
        assert!(built.len() >= 6, "{} deals: the game is too small to test", built.len());
        for (key, p) in &built {
            let count = seen.get(key).copied().unwrap_or(0) as f64;
            let (mean, sd) = (n as f64 * p, (n as f64 * p * (1.0 - p)).sqrt());
            assert!(count > 0.0, "deal never seen: {key}");
            assert!((count - mean).abs() <= 5.0 * sd, "deal {key}: {count} times, expected {mean:.1} sd {sd:.1}");
        }
    }

    /// A determinized state holds what the viewer knows where the viewer knows it: the other
    /// player's marked cards stay in their zones with their marks, the public top stays on the
    /// pile, every deck position the viewer has seen keeps its card, the viewer's own cards are
    /// untouched, and the census holds.
    #[test]
    fn determinize_keeps_every_card_the_viewer_knows_in_place() {
        let s = small_game();
        let view = s.observe(P0);
        let real = &s.zones.own[P1.index()];
        assert!(real.hand_seen.total() > 0);
        let mut rng = crate::chance::Rng::new(7);
        for _ in 0..2_000 {
            let det = view.determinize(&mut rng);
            let (o, v) = (&det.zones.own[P1.index()], &det.zones.own[P0.index()]);
            assert_eq!((o.hand_seen, o.discard_seen), (real.hand_seen, real.discard_seen));
            for k in s.kinds.slots() {
                assert!(o.hand.get(k) >= o.hand_seen.get(k) && o.discard.get(k) >= o.discard_seen.get(k));
            }
            for p in [P0, P1] {
                assert_eq!(seen_cells(&det, p, P0), seen_cells(&s, p, P0), "P{}", p.index());
            }
            assert_eq!(o.discard_top, s.zones.own[P1.index()].discard_top);
            let real = &s.zones.own[P0.index()];
            assert_eq!((v.hand, v.discard, v.deck.pool), (real.hand, real.discard, real.deck.pool));
            assert_eq!(det.zones.census(), s.zones.census());
            assert_eq!(det.zones.violation(), None);
            assert_eq!(det.observe(P0), view);
        }
    }

    /// The turn's fields of a row by name, for the two tests below.
    fn turn_fields(s: &State, viewer: Player) -> Vec<(&'static str, i16)> {
        let view = s.observe(viewer);
        let mut row = vec![0i16; encode::LEN];
        encode::encode(&view, &encode::Kinds::of(&view), &mut row).expect("fits");
        assert_eq!(encode::difference(&view, &row), None, "the row gives back every reader");
        let after_legal = encode::field::LEGAL.offset + encode::field::LEGAL.len;
        encode::FIELDS
            .iter()
            .filter(|f| f.offset >= after_legal && f.offset < encode::field::COFFERS.offset)
            .flat_map(|f| row[f.offset..f.offset + f.len].iter().map(|&v| (f.name, v)))
            .collect()
    }

    /// The same fields read from the state itself, not from any observation: the turn is public,
    /// so this is what either player's row holds.
    fn turn_fields_of_the_state(s: &State) -> Vec<(&'static str, i16)> {
        let t = &s.turn;
        let kind = match t.kind {
            TurnKind::Normal => encode::ORDINARY_TURN,
            TurnKind::Outpost => encode::OUTPOST_TURN,
            TurnKind::Possessed => encode::POSSESSED_TURN,
        };
        let mut want = vec![
            ("turn_actions", i16::from(t.actions)),
            ("turn_buys", i16::from(t.buys)),
            ("turn_coins", t.coins as i16),
            ("turn_potions", i16::from(t.potions)),
            ("turn_bought", i16::from(t.bought)),
            ("turn_kind", kind),
            ("previous_turn_same_player", i16::from(t.previous_was_mine)),
            ("outpost_played", i16::from(t.has(Flag::OutpostPlayed))),
            ("no_action_buys", i16::from(t.has(Flag::NoActionBuys))),
            ("envious_treasure", i16::from(t.has(Flag::EnviousTreasure))),
            ("cleanup_draw", i16::from(t.cleanup_draw)),
        ];
        let mut ids: Vec<(CardId, Slot)> = s.kinds.slots().map(|k| (s.id(k), k)).collect();
        ids.sort_unstable_by_key(|&(c, _)| c);
        // Way of the Mouse's card is a kind of the state and not of a row (`encode::Kinds`).
        ids.retain(|&(_, k)| s.landscapes.mouse != Some(k));
        for j in 0..encode::KINDS {
            want.push(("turn_played", ids.get(j).map_or(0, |&(_, k)| i16::from(t.played.get(k)))));
        }
        let mouse = s.landscapes.mouse.map_or(0, |k| i16::from(t.played.get(k)));
        want.push(("mouse_played", mouse));
        for j in 0..encode::KINDS {
            let on = ids.get(j).and_then(|&(_, k)| s.landscapes.traits.as_slice().iter().find(|&&(p, _)| p == k));
            want.push(("pile_trait", on.map_or(-1, |&(_, l)| s.landscape_id(l).index() as i16)));
        }
        want
    }

    /// Every field of the turn, set to a value of its own on one state: both players' rows hold
    /// each, so a field that reads anything else, such as a card only one player knows, shows
    /// here. The Deluded and Envious marks are reached only this way: no card that runs gives
    /// them.
    #[test]
    fn a_row_holds_each_field_of_the_turn_for_both_players() {
        let (mut s, _) = game(3);
        let village = slot(&s, id::VILLAGE);
        s.turn.actions = 255;
        s.turn.buys = 201;
        s.turn.coins = 32_767;
        s.turn.potions = 7;
        s.turn.bought = true;
        s.turn.cleanup_draw = 3;
        s.turn.previous_was_mine = true;
        s.turn.played.bump(village);
        for kind in [TurnKind::Normal, TurnKind::Outpost, TurnKind::Possessed] {
            s.turn.kind = kind;
            for flag in [Flag::OutpostPlayed, Flag::NoActionBuys, Flag::EnviousTreasure] {
                s.turn.flags = flag.bit();
                for viewer in [P0, P1] {
                    assert_eq!(turn_fields(&s, viewer), turn_fields_of_the_state(&s), "{kind:?} {flag:?} {viewer:?}");
                }
            }
        }
        s.turn.coins = 32_768;
        let view = s.observe(P0);
        let mut row = vec![0i16; encode::LEN];
        let e = encode::encode(&view, &encode::Kinds::of(&view), &mut row).expect_err("past the field");
        assert_eq!((e.field, e.value), ("the turn's coins", 32_768), "an error, not a wrapped number");
    }

    /// Games of kingdoms that reach the extra turns, the Potions and the Traits: at every
    /// decision, both players' rows hold the turn as the state has it.
    #[test]
    fn both_players_rows_hold_the_turn_at_every_decision_of_played_games() {
        let kingdom = [
            "Vassal",
            "Possession",
            "Outpost",
            "Market",
            "Festival",
            "Merchant",
            "Throne Room",
            "Village",
            "Smithy",
            "Militia",
        ];
        let mut seen = BTreeMap::new();
        for seed in 0..40 {
            let k = Kingdom::from_names(&kingdom, &[]).expect("runs");
            let k = k.with_trait("Cheap", "Market").and_then(|k| k.with_trait("Reckless", "Smithy")).expect("takes it");
            let mut rng = Rng::new(seed);
            let mut s = k.start(Rules::default(), &mut rng).expect("setup");
            for _ in 0..3_000 {
                if s.decision().is_none() {
                    break;
                }
                let want = turn_fields_of_the_state(&s);
                for viewer in [P0, P1] {
                    assert_eq!(turn_fields(&s, viewer), want, "seed {seed} viewer {viewer:?}");
                }
                for &(name, v) in &want {
                    if v > 0 {
                        *seen.entry((name, v.min(3))).or_insert(0u32) += 1;
                    }
                }
                let legal = s.legal();
                // Greedy play buys Possession once it has a Potion, which it seldom buys by itself.
                let d = s.decision().expect("a decision");
                let potion = Choice::Card(id::POTION);
                let pick = if seed % 2 == 0 && legal.as_slice().contains(&potion) && rng.below(3) == 0 {
                    potion
                } else {
                    choose(if seed % 4 < 2 { Agent::Greedy } else { Agent::Uniform }, d, &legal, &mut rng)
                };
                s.step(pick, &mut rng).expect("legal");
            }
        }
        for at in [
            ("turn_actions", 2),
            ("turn_buys", 2),
            ("turn_coins", 3),
            ("turn_potions", 1),
            ("turn_bought", 1),
            ("turn_kind", encode::OUTPOST_TURN),
            ("turn_kind", encode::POSSESSED_TURN),
            ("previous_turn_same_player", 1),
            ("outpost_played", 1),
            ("cleanup_draw", 3),
            ("turn_played", 2),
            ("pile_trait", 3),
        ] {
            assert!(seen.contains_key(&at), "no decision reached {at:?}: {seen:?}");
        }
    }
}
