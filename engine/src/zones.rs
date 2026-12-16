//! Where every card is, who has seen it, and the only functions that move cards.
//!
//! Representation, by zone:
//! - Hand, discard pile, trash, supply, set-aside groups: a multiset of kinds (`Counts`).
//!   Copies of one kind are interchangeable there.
//! - The discard pile also records its top card, which is public (Dominion2nd p.9).
//! - The deck: a stack of positions, one per card, top last. A position is either a known kind
//!   with who has seen it, or unknown. Unknown positions take their card from the `pool`
//!   multiset when someone draws or looks at them: the order nobody knows is not stored,
//!   because it does not exist yet. A known card can sit anywhere in the deck (B4).
//! - In play: one record per card that needs identity, with a generation counter for
//!   lose-track rules; cards that no longer need one are settled into counts (F4).
//!
//! Conservation by construction: no function here changes one zone alone. Every change is a
//! `Move` with a source and a destination, cards are created only at setup, and card code cannot
//! reach these fields (they are hidden from `cards/`).
//!
//! Who learns what (B1). Each move is one verb of `Move`, and the verb fixes its visibility;
//! card code never chooses it, and it never depends on an earlier move. Seen marks are lower
//! bounds the other player can prove:
//! - Public: both players learn the card. Its seen mark travels with it (`hand_seen`,
//!   `discard_seen`, or a deck position seen by both).
//! - Owner: the owner learns the card; so does the controller of a possessed turn (what else the
//!   possessor sees is Q-0010). For the other player it is a hidden departure from the source
//!   and an unknown arrival. Hand to deck top is always Owner; showing the card on the way is
//!   its own verb (`RevealTopdeck`).
//! - TopOnly (several cards discarded at once, and Clean-up): the number moved is public, and
//!   the card shown on top is drawn by `Chance` from the cards discarded together. Not the
//!   player's choice and not the highest slot: a choice would add a decision to every turn,
//!   and a fixed order would tell the other player which kinds were not discarded. The others
//!   move as Owner. Assumption (Q-0004, Q-0009); the rulebook leaves the order to the player
//!   (Dominion2nd p.5, p.7).
//! - Hidden: nobody learns which cards moved (a whole deck put into the discard pile).
//! - A hidden departure from a zone with seen marks lowers the seen count of every kind it could
//!   have been by one, saturating at zero, not only the true kind's. Otherwise the other player
//!   could tell apart two states that differ only in which card left.
//! - A shuffle turns the discard pile into unknown deck positions and clears its seen marks and
//!   its top.
//! - After any card leaves the discard pile through a search of it (Harbinger, The Moon's Gift,
//!   Bad Omens), the new top is drawn by `Chance` from what is left and becomes public, whichever
//!   card moved: the pile's order need not be kept (Dominion2nd p.9), and a rule that redraws only
//!   when the top moved would tell the other player whether it did (assumption, Q-0004).
//! - A deck that is too short for a verb that takes cards from it (draw, look, reveal, discard,
//!   trash, move to hand): first every position left in it is fixed (an unknown position gets its
//!   kind from `pool` through `Chance`, seen by nobody), then the shuffled discard pile becomes
//!   the unknown positions beneath them, then the verb runs (Dominion2nd p.8). Fixing first keeps
//!   the old cards above the new ones although the pool is one multiset.
//! - A move whose card has left its source does nothing and reports `moved: 0`. `Counts`
//!   checks before it subtracts, so an underflow is not reachable.

use crate::chance::Chance;
use crate::ids::{Player, Slot};
use crate::state::{HostSet, Inline, MAX_KINDS};
use crate::turn::Outcome;

/// A multiset of kinds, indexed by `Slot`. A count fits a `u8`: no kind has more than 60
/// copies in a two-player game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Counts([u8; MAX_KINDS]);

impl Default for Counts {
    fn default() -> Counts {
        Counts([0; MAX_KINDS])
    }
}

impl Counts {
    pub(crate) fn get(&self, s: Slot) -> u8 {
        self.0[s.index()]
    }

    pub(crate) fn total(&self) -> u16 {
        self.0.iter().map(|&n| n as u16).sum()
    }

    fn add(&mut self, s: Slot) {
        self.0[s.index()] += 1;
    }

    /// For per-turn play counts (`Turn::played`): stops at 255, which only ever answers
    /// "first play or not".
    pub(crate) fn bump(&mut self, s: Slot) {
        self.0[s.index()] = self.0[s.index()].saturating_add(1);
    }

    /// `false`, and no change, when there is no such card.
    fn remove(&mut self, s: Slot) -> bool {
        match self.0[s.index()].checked_sub(1) {
            Some(n) => {
                self.0[s.index()] = n;
                true
            }
            None => false,
        }
    }

    /// The hidden-departure rule: every kind with a seen mark loses one.
    fn forget_one_of_each(&mut self) {
        for n in &mut self.0 {
            *n = n.saturating_sub(1);
        }
    }
}

/// Which players know a card's identity. Bit `i` is player `i`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Seen(u8);

impl Seen {
    pub(crate) const NOBODY: Seen = Seen(0);
    pub(crate) const BOTH: Seen = Seen(0b11);

    pub(crate) const fn only(p: Player) -> Seen {
        Seen(1 << p.0)
    }

    pub(crate) fn by(self, p: Player) -> bool {
        self.0 & (1 << p.0) != 0
    }
}

/// One deck position: `UNKNOWN`, or a kind in the low 6 bits with who has seen it in the high 2
/// bits. `UNKNOWN` is the bit pattern of slot 63 seen by both, and `MAX_KINDS` is 63, so no
/// known position can take it. A known position may be seen by nobody: a kind fixed before a
/// shuffle goes beneath it. No `Default`: an empty deck's cells are `UNKNOWN` past `len`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cell(u8);

impl Cell {
    pub(in crate::kernel) const UNKNOWN: Cell = Cell(0xFF);

    pub(in crate::kernel) fn known(card: Slot, seen: Seen) -> Cell {
        Cell(card.0 | (seen.0 << 6))
    }

    pub(in crate::kernel) fn card(self) -> Option<(Slot, Seen)> {
        (self != Cell::UNKNOWN).then_some((Slot(self.0 & 0x3F), Seen(self.0 >> 6)))
    }
}
const _: () = assert!(MAX_KINDS < 64, "slot 63 is the unknown marker of a deck Cell");

/// Most cards one deck can hold. Setup refuses a game with more cards than this, since one
/// player could end up holding them all in the deck (capacity table).
pub(crate) const DECK_CAP: usize = 320;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Deck {
    /// Positions, bottom first, top last.
    cells: [Cell; DECK_CAP],
    len: u16,
    /// The kinds of the `UNKNOWN` positions; their total equals the number of such positions.
    pool: Counts,
}

/// One player's zones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Own {
    hand: Counts,
    /// The part of `hand` the other player knows. A lower bound, never read from the true hand.
    hand_seen: Counts,
    deck: Deck,
    discard: Counts,
    /// The part of `discard` the other player saw arrive.
    discard_seen: Counts,
    /// The top card of the discard pile, public. Assumption (Q-0004, Q-0009): after Clean-up,
    /// and after any several-at-once discard, the top is drawn by `Chance` from the cards
    /// discarded together (hand and in-play cards alike at Clean-up). A fixed order would show
    /// the highest kind and so tell the other player which kinds were not there (B3).
    discard_top: Option<Slot>,
    /// Reserve cards on the Tavern mat. Public.
    tavern: Counts,
    /// Cards set aside face up by the effect now resolving (Library's skipped Actions, the cards
    /// Bandit reveals). Public. One open group per player at a time (capacity table).
    aside: Counts,
    /// Possession: the possessed player's trashed cards, set aside until after Clean-up.
    possessed_trash: Counts,
    /// Cards picked so far by a set pick in progress (G3). They stay in their zone for every
    /// rule; this only marks them. Picks are non-decreasing, so the floor is the highest kind.
    /// Cleared when the pick completes; `observe` clears it for the other player.
    selected: Counts,
}

/// A supply pile. M1 piles are all `Uniform`; the other orders let split piles, Knights,
/// Ruins and Castles extend this enum instead of replacing the supply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PileOrder {
    Uniform(Slot),
    /// Split and rotating piles. Castles need 8 (later work, capacity table).
    Runs(Inline<Slot, 4>),
    Shuffled {
        top: Option<Slot>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Supply {
    counts: Counts,
    piles: Inline<Pile, 24>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pile {
    order: PileOrder,
    in_supply: bool,
    tokens: [u8; 2],
}

/// A handle to a card in play. `gen` changes when the card leaves play, so an effect that
/// looks for "this" after the card moved finds nothing (the lose-track rule). Made only here:
/// card code cannot build one (B6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayRef {
    ix: u8,
    gen: u8,
}

impl PlayRef {
    pub(crate) fn ix(self) -> u8 {
        self.ix
    }
}

/// In-play records. `HostSet` is a `u64`, so at most 64. Setup refuses a kingdom where more
/// records could be pinned at once (capacity table, B4).
pub(crate) const IN_PLAY_CAP: usize = 64;

/// No `Default`: an unused record is `Played::EMPTY`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Played {
    live: bool,
    gen: u8,
    /// Order of entering play.
    seq: u8,
    owner: Player,
    card: Slot,
    /// Overlord (Empires rulebook wording, Q-0007): the kind this card has taken on while in play.
    acts_as: Option<Slot>,
    /// The cards that leave play no earlier than this one: the Throne Room, Royal Carriage or
    /// Band of Misfits that played it adds itself (G2). Never derived from the frame stack. A set
    /// of in-play records, so it holds every record there is: any number of Royal Carriages can
    /// keep one card (Dominion-Adventures-Rules p.14-15) and none is lost.
    keeps: HostSet,
    /// Players unaffected by the current play of this card (Moat).
    unaffected: u8,
    /// A play of this card is in progress, or its after-play window is open.
    busy: bool,
}

impl Played {
    pub(in crate::kernel) const EMPTY: Played = Played {
        live: false,
        gen: 0,
        seq: 0,
        owner: Player::P0,
        card: Slot::FIRST,
        acts_as: None,
        keeps: HostSet::EMPTY,
        unaffected: 0,
        busy: false,
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct InPlay {
    cards: [Played; IN_PLAY_CAP],
    next_seq: u8,
    /// Cards in play that need no identity any more, per owner (F4).
    settled: [Counts; Player::COUNT],
}

/// A set-aside card with identity: Way of the Mouse's card, Inheritance's card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Aside {
    pub(in crate::kernel) card: Slot,
    pub(in crate::kernel) owner: Option<Player>,
    pub(in crate::kernel) seen: Seen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Zones {
    own: [Own; Player::COUNT],
    supply: Supply,
    trash: Counts,
    play: InPlay,
    /// Bounded by the rules: one Mouse card, one Inheritance card per player (capacity table).
    kept_aside: Inline<Aside, 4>,
}

/// A place a card can be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Loc {
    Hand(Player),
    /// The whole deck, for counts; the top for a move.
    Deck(Player),
    /// The top `n` positions of the deck, for a set pick among cards the owner has looked at
    /// (The Sun's Gift). Fewer when the deck is shorter.
    DeckTop(Player, u8),
    Discard(Player),
    /// Cards `p` has in play, with or without an identity record.
    InPlay(Player),
    Tavern(Player),
    /// The open face-up set-aside group of a player.
    Aside(Player),
    PossessedTrash(Player),
    Supply,
    Trash,
}

impl Loc {
    /// The player in whose possession a card here is, for `State::types_of`.
    pub(crate) fn owner(self) -> Option<Player> {
        match self {
            Loc::Hand(p)
            | Loc::Deck(p)
            | Loc::DeckTop(p, _)
            | Loc::Discard(p)
            | Loc::InPlay(p)
            | Loc::Tavern(p)
            | Loc::Aside(p)
            | Loc::PossessedTrash(p) => Some(p),
            Loc::Supply | Loc::Trash => None,
        }
    }
}

/// Who sees a move. Fixed by the verb, never chosen by card code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Vis {
    Public,
    Owner,
    TopOnly,
    Hidden,
}

/// The closed list of moves, each with its source, destination and visibility (B1). Every
/// `Step` that moves a card is one of these; `Zones::apply` is the one function that performs
/// them. "Deck top" means the top position; a known position keeps its seen mark when it moves.
/// Every verb that takes cards from the deck follows the short-deck rule of the module
/// documentation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Move {
    /// Deck top to hand. Owner.
    Draw,
    /// Fixes the top `n` positions' kinds without moving them. Owner.
    Look(u8),
    /// A card in hand becomes seen by both; it stays. Public.
    Reveal(Slot),
    /// Every card in hand becomes seen by both. Public.
    RevealHand,
    /// Deck top to the open set-aside group, face up. Public.
    RevealTop,
    /// The top `n` deck positions become seen by both; they stay. Public.
    RevealInPlace(u8),
    /// Deck top to hand, shown. Public.
    TopToHand,
    /// Every card in the discard pile becomes seen by both. Public.
    RevealDiscard,
    /// Supply to discard pile, hand or deck top. Public.
    Gain(Slot, crate::turn::GainTo),
    /// Any zone to the trash. Public.
    Trash(Slot, Loc),
    /// Hand or another zone to the discard pile, one card. Public.
    Discard(Slot, Loc),
    /// Hand to deck top. Owner, always.
    Topdeck(Slot),
    /// Hand to deck top, shown on the way. Public (Bureaucrat).
    RevealTopdeck(Slot),
    /// Discard pile to deck top after a search. Owner. The new top of the discard pile is drawn
    /// by `Chance`.
    DiscardToDeck(Slot),
    /// Discard pile to deck top, a card the effect names. Public. The new top is drawn by
    /// `Chance`.
    DiscardToDeckShown(Slot),
    /// Hand to the open set-aside group. Public.
    SetAside(Slot),
    /// The `i`-th deck position to the discard pile or the trash. Public.
    DiscardFromDeck(u8),
    TrashFromDeck(u8),
    /// A known position from `at` down moves up to `at`. Owner.
    PlaceKnown(Slot, u8),
    /// Several cards from one zone to the discard pile at once. TopOnly.
    DiscardMany(Loc),
    /// Several cards from one zone to the trash at once. Public. The trash windows open after
    /// all have moved, one per card (Dominion-Rules-DarkAges p.3, p.6).
    TrashMany(Loc),
    /// The open set-aside group, or its cards of one type (a bit index), to the discard pile at
    /// once. Public: the cards were face up; the top is drawn by `Chance` as for TopOnly.
    DiscardAside(Option<u8>),
    /// The open set-aside group and every deck position become the deck's unknown positions.
    /// The group's cards were public; which position each took is hidden.
    ShuffleAsideIntoDeck,
    /// The whole deck to the discard pile. Hidden; the new top is drawn by `Chance`.
    DeckToDiscard,
    /// Hand, discard pile, deck top, Tavern mat or the Supply into play. Public.
    EnterPlay(Slot, Loc),
    /// Play to the Tavern mat, the discard pile, a pile, or the trash. Public.
    LeavePlay(PlayRef, Loc),
    /// The discard pile becomes the unknown part of the deck, beneath its fixed positions.
    Shuffle,
}

impl Move {
    pub(crate) fn vis(self) -> Vis {
        match self {
            Move::Draw | Move::Look(_) | Move::Topdeck(_) | Move::DiscardToDeck(_) | Move::PlaceKnown(..) => Vis::Owner,
            Move::DiscardMany(_) => Vis::TopOnly,
            Move::DeckToDiscard | Move::Shuffle | Move::ShuffleAsideIntoDeck => Vis::Hidden,
            Move::Reveal(_)
            | Move::RevealHand
            | Move::RevealTop
            | Move::RevealInPlace(_)
            | Move::TopToHand
            | Move::RevealDiscard
            | Move::Gain(..)
            | Move::Trash(..)
            | Move::Discard(..)
            | Move::RevealTopdeck(_)
            | Move::DiscardToDeckShown(_)
            | Move::SetAside(_)
            | Move::DiscardFromDeck(_)
            | Move::TrashFromDeck(_)
            | Move::TrashMany(_)
            | Move::DiscardAside(_)
            | Move::EnterPlay(..)
            | Move::LeavePlay(..) => Vis::Public,
        }
    }
}

impl Zones {
    /// Performs one move for `owner` and updates seen marks and the public discard top as the
    /// module documentation says. `controller` also learns what `owner` learns (Possession).
    pub(crate) fn apply(&mut self, owner: Player, controller: Player, m: Move, chance: &mut dyn Chance) -> Outcome {
        todo!("{owner:?} {controller:?} {m:?}")
    }

    /// Whether the deck is empty, so the draw step must shuffle first. A shuffle is a step a
    /// later card can react to (G1). For a verb that needs `n` cards from a deck holding fewer,
    /// the step fixes every position left, then shuffles, then runs the verb on `n` cards
    /// (module documentation, Dominion2nd p.8).
    pub(crate) fn deck_empty(&self, owner: Player) -> bool {
        self.own[owner.index()].deck.len == 0
    }

    pub(crate) fn known_top(&self, owner: Player, i: u8) -> Option<Slot> {
        let deck = &self.own[owner.index()].deck;
        let at = (deck.len as usize).checked_sub(1 + i as usize)?;
        deck.cells[at].card().map(|(card, _)| card)
    }

    /// Moves a card from a zone into play and returns its handle. When every record is in use,
    /// first settles one that needs no identity (F4).
    pub(crate) fn enter_play(&mut self, owner: Player, card: Slot, from: Loc) -> PlayRef {
        todo!("{owner:?} {card:?} {from:?}")
    }

    /// Overlord: the card takes another kind's identity until it leaves play.
    pub(crate) fn act_as(&mut self, r: PlayRef, card: Slot) {
        todo!("{r:?} {card:?}")
    }

    /// `host` leaves play no earlier than `r` (G2).
    pub(crate) fn keep(&mut self, r: PlayRef, host: PlayRef) {
        todo!("{r:?} {host:?}")
    }

    /// `None` when the card has left play since `r` was taken.
    pub(crate) fn find(&self, r: PlayRef) -> Option<&Played> {
        todo!("{r:?}")
    }

    pub(crate) fn mark_unaffected(&mut self, r: PlayRef, p: Player) {
        todo!("{r:?} {p:?}")
    }

    /// Clean-up: the cards that stay. A card stays if a pending effect names it as a host, or if
    /// it is kept by a card that stays. A fixed point over `keeps`, computed each Clean-up. A
    /// card's own Duration test reads `State::behavior_of`, so an inherited Duration stays.
    pub(crate) fn staying(&self, hosts: HostSet) -> HostSet {
        todo!("{hosts:?}")
    }

    /// A record can be settled when it is not busy, keeps nothing, is kept by nothing, is not
    /// a host of a pending effect, and acts as no other card.
    fn settle_one(&mut self, pending_hosts: HostSet) -> bool {
        todo!("{pending_hosts:?}")
    }

    pub(crate) fn count(&self, at: Loc, card: Slot) -> u8 {
        todo!("{at:?} {card:?}")
    }

    pub(crate) fn size(&self, at: Loc) -> u16 {
        todo!("{at:?}")
    }

    /// Kinds present in `at` and not yet selected, ascending by slot, from `floor`.
    pub(crate) fn kinds_in(&self, at: Loc, floor: Slot, f: &mut dyn FnMut(Slot)) {
        todo!("{at:?} {floor:?}")
    }

    /// Marks one card of `card` in `at` as selected by the set pick in progress.
    pub(crate) fn select(&mut self, at: Loc, card: Slot) {
        todo!("{at:?} {card:?}")
    }

    pub(crate) fn selected(&self, p: Player) -> &Counts {
        &self.own[p.index()].selected
    }

    /// Sum over every zone, per kind. Constant over a game; the selfcheck compares it with the
    /// setup totals after every step.
    pub(crate) fn census(&self) -> Counts {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A2 (round 2): no known position equals `UNKNOWN`, for every slot a game can have and every
    /// set of players who saw it, and each decodes back to itself.
    #[test]
    fn deck_cell_never_reads_as_unknown() {
        for slot in 0..MAX_KINDS as u8 {
            for seen in 0..4u8 {
                let cell = Cell::known(Slot(slot), Seen(seen));
                assert_ne!(cell, Cell::UNKNOWN, "slot {slot} seen {seen:#b}");
                assert_eq!(cell.card(), Some((Slot(slot), Seen(seen))));
            }
        }
        assert_eq!(Cell::UNKNOWN.card(), None);
    }
}
