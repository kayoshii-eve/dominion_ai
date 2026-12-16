//! Where every card is, who has seen it, and the only functions that move cards.
//!
//! Representation, by zone:
//! - Hand, discard pile, trash, supply, the unknown part of a deck, set-aside groups: a
//!   multiset of kinds (`Counts`). Copies of one kind are interchangeable there.
//! - The discard pile also records its top card, which is public (Dominion2nd p.9).
//! - The deck: known cards on top, a `Counts` pool whose order nobody knows, known cards at the
//!   bottom. The pool's order is not stored because it does not exist yet: the next card is
//!   chosen by `Chance` when someone draws or looks at it.
//! - In play: one record per card that needs identity, with a generation counter for
//!   lose-track rules; cards that no longer need one are settled into counts (F4).
//!
//! Conservation by construction: no function here changes one zone alone. Every change is a
//! move with a source and a destination, cards are created only at setup, and card code cannot
//! reach these fields (they are private to this module).

use crate::chance::Chance;
use crate::ids::{Player, Slot};
use crate::state::{HostSet, Inline, MAX_KINDS};

/// A multiset of kinds, indexed by `Slot`. A count fits a `u8`: no kind has more than 60
/// copies in a two-player game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Counts([u8; MAX_KINDS]);

impl Counts {
    pub(crate) fn get(&self, s: Slot) -> u8 {
        self.0[s.0 as usize]
    }

    pub(crate) fn total(&self) -> u16 {
        self.0.iter().map(|&n| n as u16).sum()
    }

    fn add(&mut self, s: Slot) {
        self.0[s.0 as usize] += 1;
    }

    fn remove(&mut self, s: Slot) {
        self.0[s.0 as usize] -= 1;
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

/// A card whose position in a deck is fixed, and who knows which card it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Placed {
    pub(crate) card: Slot,
    pub(crate) seen: Seen,
}

/// Known deck-top positions per player. See the capacity table (F4).
pub(crate) const TOP_CAP: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Deck {
    /// Known cards on top, top first.
    top: Inline<Placed, TOP_CAP>,
    /// Cards whose order nobody knows.
    pool: Counts,
    /// Known cards at the bottom, bottom first.
    bottom: Inline<Placed, 4>,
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
    /// The top card of the discard pile, public. Assumption (Q-0004): after Clean-up the top is
    /// the last card moved there, and Clean-up moves the hand after the cards in play, in
    /// ascending `Slot` order, so the hand's highest kind ends on top.
    discard_top: Option<Slot>,
    /// Reserve cards on the Tavern mat. Public.
    tavern: Counts,
    /// Cards set aside face up by the effect now resolving (Library's skipped Actions, the cards
    /// Bandit reveals). Public. One open group per player at a time (design document F4).
    aside: Counts,
    /// Possession: the possessed player's trashed cards, set aside until after Clean-up.
    possessed_trash: Counts,
    /// Cards picked so far by a set pick in progress (G3). They stay in their zone for every
    /// rule; this only marks them. Picks are non-decreasing, so the floor is the highest kind.
    selected: Counts,
}

/// A supply pile. M1 piles are all `Uniform`; the other orders let split piles, Knights,
/// Ruins and Castles extend this enum instead of replacing the supply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PileOrder {
    Uniform(Slot),
    Runs(Inline<Slot, 4>),
    Shuffled { top: Option<Slot> },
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
/// looks for "this" after the card moved finds nothing (the lose-track rule).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct PlayRef {
    pub(crate) ix: u8,
    pub(crate) gen: u8,
}

/// In-play records. `HostSet` is a `u64`, so at most 64.
pub(crate) const IN_PLAY_CAP: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Played {
    live: bool,
    gen: u8,
    /// Order of entering play.
    seq: u8,
    owner: Player,
    card: Slot,
    /// Overlord (Empires rulebook wording, Q-0007): the kind this card has taken on while in play.
    acts_as: Option<Slot>,
    /// The cards that stay in play as long as this one stays: the Throne Room, Royal Carriage or
    /// Band of Misfits that played it adds itself (G2). Never derived from the frame stack.
    keeps: [u8; 8],
    /// Players unaffected by the current play of this card (Moat).
    unaffected: u8,
    /// A play of this card is in progress, or its after-play window is open.
    busy: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct InPlay {
    cards: [Played; IN_PLAY_CAP],
    next_seq: u8,
    /// Cards in play that need no identity any more, per owner (F4).
    settled: [Counts; Player::COUNT],
}

/// A set-aside card with identity: Way of the Mouse's card, Inheritance's card.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Aside {
    pub(crate) card: Slot,
    pub(crate) owner: Option<Player>,
    pub(crate) seen: Seen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Zones {
    own: [Own; Player::COUNT],
    supply: Supply,
    trash: Counts,
    play: InPlay,
    kept_aside: Inline<Aside, 4>,
}

/// A place a card can be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Loc {
    Hand(Player),
    DeckTop(Player),
    DeckBottom(Player),
    Discard(Player),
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
            | Loc::DeckTop(p)
            | Loc::DeckBottom(p)
            | Loc::Discard(p)
            | Loc::Tavern(p)
            | Loc::Aside(p)
            | Loc::PossessedTrash(p) => Some(p),
            Loc::Supply | Loc::Trash => None,
        }
    }
}

/// Who sees a move. Fixed by the rule a step implements, never chosen by card code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Vis {
    /// Both players see which card moved (gains, plays, reveals, attack discards).
    Public,
    /// The owner sees it; so does whoever controls the owner's turn (Possession).
    Owner,
    /// Nobody learns which card it was.
    Hidden,
}

impl Zones {
    /// Moves one card. Updates seen marks and the discard pile's public top card.
    pub(crate) fn mv(&mut self, owner: Player, card: Slot, from: Loc, to: Loc, vis: Vis) {
        todo!("{owner:?} {card:?} {from:?} {to:?} {vis:?}")
    }

    /// Takes the top card of `owner`'s deck to `to`. Returns `None` when the deck is empty: the
    /// caller (the draw step) shuffles first, because a shuffle is a step a later card can
    /// react to (G1). Drawing one card at a time and shuffling when empty has the same outcome
    /// as the rulebook's "shuffle first when more cards are needed than are left"
    /// (Dominion2nd p.8), because every card left in the deck is taken by that operation.
    pub(crate) fn take_top(&mut self, owner: Player, to: Loc, vis: Vis, chance: &mut dyn Chance) -> Option<Slot> {
        todo!("top, then pool via chance, then bottom: {owner:?} {to:?} {vis:?}")
    }

    /// The discard pile becomes the deck's pool. Seen marks of the discard pile are cleared.
    pub(crate) fn shuffle(&mut self, owner: Player) {
        todo!("{owner:?}")
    }

    /// Looks at the `i`-th card from the top without moving it: fixes its identity (via
    /// `chance` if it was in the pool) and records it in `top` with `seen`. "Look at" leaves
    /// the card where it was (Dominion2nd p.8).
    pub(crate) fn peek_top(&mut self, owner: Player, i: u8, lookers: Seen, chance: &mut dyn Chance) -> Option<Slot> {
        todo!("{owner:?} {i} {lookers:?}")
    }

    pub(crate) fn top_at(&self, owner: Player, i: u8) -> Option<Placed> {
        self.own[owner.index()].deck.top.as_slice().get(i as usize).copied()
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

    /// `host` stays in play as long as `r` stays (G2).
    pub(crate) fn keep(&mut self, r: PlayRef, host: PlayRef) {
        todo!("{r:?} {host:?}")
    }

    /// Moves a card out of play. Bumps its generation, so old `PlayRef`s stop resolving.
    pub(crate) fn leave_play(&mut self, r: PlayRef, to: Loc) {
        todo!("{r:?} {to:?}")
    }

    /// `None` when the card has left play since `r` was taken.
    pub(crate) fn find(&self, r: PlayRef) -> Option<&Played> {
        todo!("{r:?}")
    }

    pub(crate) fn mark_unaffected(&mut self, r: PlayRef, p: Player) {
        todo!("{r:?} {p:?}")
    }

    /// Clean-up: the cards that stay. A card stays if a pending effect names it as a host, or if
    /// it is kept by a card that stays. A fixed point over `keeps`, computed each Clean-up.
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
