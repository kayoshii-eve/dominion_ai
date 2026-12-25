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
//! `Move` with a source and a destination, or an entry into play (`Zones::enter_play`); cards are
//! created only by `Zones::new`, and card code cannot reach these fields (they are hidden from
//! `cards/`).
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
//! - When cards leave the discard pile by their kind (a search of it: Harbinger, The Moon's Gift,
//!   Bad Omens), the card on top stays while the pile holds another of its kind: which copy left is
//!   its owner's to say, and shows nobody anything (Q-0004). When the last of the top's kind
//!   leaves, or the move names the top itself (`Loc::DiscardTop`), the top has gone, and the new one
//!   is drawn by `Chance` from what is left: the pile's order is not kept (Dominion2nd p.9). The
//!   other player sees that the top has gone, so it knows that card where it went, also when the
//!   move is Owner. A top that stays says only that the card that left was not the last of its kind.
//! - A deck that is too short for a verb that takes cards from it (draw, look, reveal, discard,
//!   trash, move to hand): the step applies `Move::Shuffle` first, which fixes every position
//!   left (an unknown position gets its kind from `pool` through `Chance`, seen by nobody), then
//!   makes the discard pile the unknown positions beneath them; then the verb runs
//!   (Dominion2nd p.8). Fixing first keeps the old cards above the new ones although the pool is
//!   one multiset. No verb shuffles by itself, so the step can open the shuffle window (G1).
//! - A move whose card has left its source does nothing and reports `moved: 0`. `Counts`
//!   checks before it subtracts, so an underflow is not reachable.

use crate::chance::{Chance, DrawEvent, DrawKind};
use crate::ids::{Player, Slot};
use crate::state::{HostSet, Inline, KindTable, MAX_KINDS};
use crate::turn::{GainTo, Outcome};

/// A multiset of kinds, indexed by `Slot`. A count fits a `u8`: `Zones::new` refuses more than
/// 255 cards of one kind, and no kind has more than 60 copies in a two-player game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Counts([u8; MAX_KINDS]);

impl Default for Counts {
    fn default() -> Counts {
        Counts([0; MAX_KINDS])
    }
}

// Every index here is a `Slot`, which is below `MAX_KINDS` (ids.rs), the array's length.
impl Counts {
    pub(crate) fn get(&self, s: Slot) -> u8 {
        self.0[s.index()]
    }

    pub(in crate::kernel) fn by_slot(&self) -> [u8; MAX_KINDS] {
        self.0
    }

    pub(crate) fn total(&self) -> u16 {
        self.0.iter().map(|&n| n as u16).sum()
    }

    /// Cannot pass 255: a zone holds at most the census of a kind, which `Zones::new` caps at
    /// 255, and seen marks and picks never pass the count they mark.
    fn add(&mut self, s: Slot) {
        self.0[s.index()] += 1;
    }

    fn add_all(&mut self, other: &Counts) {
        for (s, n) in other.iter() {
            self.0[s.index()] += n;
        }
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

    /// A seen card of this kind left in public: one mark fewer, stopping at zero.
    fn forget(&mut self, s: Slot) {
        self.0[s.index()] = self.0[s.index()].saturating_sub(1);
    }

    /// The hidden-departure rule: every kind with a seen mark loses one.
    fn forget_one_of_each(&mut self) {
        for n in &mut self.0 {
            *n = n.saturating_sub(1);
        }
    }

    /// The kinds present, ascending by slot, with their counts.
    pub(in crate::kernel) fn iter(&self) -> impl Iterator<Item = (Slot, u8)> + '_ {
        Slot::all().zip(self.0.iter().copied()).filter(|&(_, n)| n > 0)
    }

    /// This multiset with `n` cards of kind `s`.
    pub(in crate::kernel) fn with(mut self, s: Slot, n: u8) -> Counts {
        self.0[s.index()] = n;
        self
    }
}

/// Which players know a card's identity. Bit `i` is player `i`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Seen(u8);

impl Seen {
    pub(crate) const NOBODY: Seen = Seen(0);
    pub(crate) const BOTH: Seen = Seen(0b11);

    pub(crate) const fn only(p: Player) -> Seen {
        Seen(1 << p.index())
    }

    pub(crate) fn by(self, p: Player) -> bool {
        self.0 & (1 << p.index()) != 0
    }

    fn and(self, other: Seen) -> Seen {
        Seen(self.0 | other.0)
    }

    fn without(self, p: Player) -> Seen {
        Seen(self.0 & !(1 << p.index()))
    }
}

/// One deck position: `UNKNOWN`, or a kind in the low 6 bits with who has seen it in the high 2
/// bits. `UNKNOWN` is the bit pattern of slot 63 seen by both. A `Slot` is below `MAX_KINDS`,
/// which is 63, so no known position can take it, and every pattern whose low 6 bits are 63
/// reads as unknown. A known position may be seen by nobody: a kind fixed before a shuffle goes
/// beneath it. No `Default`: an empty deck's cells are `UNKNOWN` past `len`.
/// Ordered by those bits, so that a list of cards kept in this order is one value for one multiset
/// (`Waiting`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Cell(u8);

impl Cell {
    pub(in crate::kernel) const UNKNOWN: Cell = Cell(0xFF);

    pub(in crate::kernel) fn known(card: Slot, seen: Seen) -> Cell {
        Cell(card.index() as u8 | seen.0 << 6)
    }

    pub(in crate::kernel) fn card(self) -> Option<(Slot, Seen)> {
        Slot::new((self.0 & 0x3F) as usize).map(|s| (s, Seen(self.0 >> 6)))
    }

    fn without(self, p: Player) -> Cell {
        match self.card() {
            Some((card, seen)) => Cell::known(card, seen.without(p)),
            None => self,
        }
    }
}
const _: () = assert!(MAX_KINDS < 64, "slot 63 is the unknown marker of a deck Cell");

/// Most cards one deck can hold. `Zones::new` refuses a game with more cards than this, and
/// moves conserve cards, so no deck reaches it; a move that would pass it does nothing.
///
/// 1024 is the bound `tools/cards/capacity.py` derives from `data/cards` for a two-player game
/// of any expansion (771 cards, `capacity.py --check` fails when the cap is below it) rounded up
/// to a power of two: 253 cards of headroom for the Black Market deck, which the bound leaves
/// out, and for pile sizes the data does not hold. The positions are `u16` (`Deck::len`) and a
/// kind holds at most 255 cards (`Zones::new`), so the cap could grow to 65,535 without a wider
/// type.
pub(crate) const DECK_CAP: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Deck {
    /// Positions, bottom first, top last. `UNKNOWN` past `len`, so that two decks holding the
    /// same positions compare equal.
    pub(in crate::kernel) cells: [Cell; DECK_CAP],
    pub(in crate::kernel) len: u16,
    /// The kinds of the `UNKNOWN` positions; their total equals the number of such positions.
    pub(in crate::kernel) pool: Counts,
}

// Every index into `cells` here is below `len` (from `at`, `find_seen`, or a loop to `len`), or
// is `len` itself in `push` and `remove`; `len` never passes `DECK_CAP` (`push` checks, and the
// moves that grow a deck at once check `len + n` first).
impl Deck {
    const EMPTY: Deck = Deck { cells: [Cell::UNKNOWN; DECK_CAP], len: 0, pool: Counts([0; MAX_KINDS]) };

    fn len(&self) -> usize {
        self.len as usize
    }

    /// The index in `cells` of the position `i` from the top (0 is the top).
    fn at(&self, i: usize) -> Option<usize> {
        self.len().checked_sub(i + 1)
    }

    fn cells(&self) -> &[Cell] {
        &self.cells[..self.len()]
    }

    /// `false`, and no change, when the deck is full.
    fn push(&mut self, c: Cell) -> bool {
        let len = self.len();
        let Some(top) = self.cells.get_mut(len) else { return false };
        *top = c;
        self.len += 1;
        true
    }

    fn remove(&mut self, ix: usize) {
        let len = self.len();
        self.cells.copy_within(ix + 1..len, ix);
        self.len -= 1;
        self.cells[self.len()] = Cell::UNKNOWN;
    }

    /// The kind at `ix`, drawn from the pool by `Chance` when the position is unknown, now known
    /// to `learners` as well as to whoever knew it before.
    fn fix(&mut self, ix: usize, learners: Seen, pick: &mut Picker<'_>, owner: Player) -> Option<(Slot, Seen)> {
        let (card, seen) = match self.cells[ix].card() {
            Some((card, seen)) => (card, seen.and(learners)),
            None => (pick.take(owner, &mut self.pool)?, learners),
        };
        self.cells[ix] = Cell::known(card, seen);
        Some((card, seen))
    }

    /// Every card in the deck, known positions and pool.
    fn contents(&self) -> Counts {
        let mut c = self.pool;
        for cell in self.cells() {
            if let Some((card, _)) = cell.card() {
                c.add(card);
            }
        }
        c
    }

    /// The index of the nearest position to the top, from top position `from` down to `to`
    /// (both counted from the top, `to` exclusive), that `p` has seen holding `card`.
    fn find_seen(&self, p: Player, card: Slot, from: usize, to: usize) -> Option<usize> {
        let hi = self.at(from)?;
        let lo = self.len().saturating_sub(to);
        (lo..=hi).rev().find(|&ix| matches!(self.cells[ix].card(), Some((c, s)) if c == card && s.by(p)))
    }
}

/// One player's zones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Own {
    pub(in crate::kernel) hand: Counts,
    /// The part of `hand` the other player knows. A lower bound, never read from the true hand.
    pub(in crate::kernel) hand_seen: Counts,
    pub(in crate::kernel) deck: Deck,
    pub(in crate::kernel) discard: Counts,
    /// The part of `discard` the other player saw arrive.
    pub(in crate::kernel) discard_seen: Counts,
    /// The top card of the discard pile, public. It stays when another card leaves the pile
    /// (Q-0004). Assumption (Q-0004, Q-0009): after Clean-up, and after any several-at-once
    /// discard, the top is drawn by `Chance` from the cards discarded together (hand and in-play
    /// cards alike at Clean-up). A fixed order would show the highest kind and so tell the other
    /// player which kinds were not there (B3).
    pub(in crate::kernel) discard_top: Option<Slot>,
    /// Reserve cards on the Tavern mat. Public.
    tavern: Counts,
    /// The Island mat: cards its owner's Islands put there for the rest of the game. Public.
    island: Counts,
    /// The Native Village mat, face down: its owner may look at it at any time, the other player
    /// sees how many cards it holds.
    pub(in crate::kernel) village: Counts,
    /// The part of `village` the other player knows, as `hand_seen` is of the hand.
    pub(in crate::kernel) village_seen: Counts,
    /// Cards set aside face down with no effect left to bring them back, whichever card put them
    /// there: they stay to the end of the game. Known to whom, as on the Native Village mat.
    pub(in crate::kernel) stranded: Counts,
    pub(in crate::kernel) stranded_seen: Counts,
    /// Cards set aside face up by the effect now resolving (Library's skipped Actions, the cards
    /// Bandit reveals). Public. One open group per player at a time (capacity table).
    pub(in crate::kernel) aside: Counts,
    /// Possession: the possessed player's trashed cards, set aside until after Clean-up.
    pub(in crate::kernel) possessed_trash: Counts,
    /// Who has seen the card this player drew last: the player, whoever controlled the turn it
    /// was drawn in, and a player who had seen its deck position. A frame that holds "the card
    /// just drawn" (Library's `Skip`) is known to whoever is marked here (`frame::Hidden::drawn`).
    /// Who saw a deck position is public, so this is too. An observation keeps it only while a frame
    /// holds that card (`observe::mask_frames`).
    pub(in crate::kernel) drawn_seen: Seen,
    /// Cards picked so far by a set pick in progress (G3). They stay in their zone for every
    /// rule; this only marks them. Picks are non-decreasing, so the floor is the highest kind.
    /// The bulk move that takes the selection (`DiscardMany`, `TrashMany`) clears it, and so does
    /// `Zones::clear_selected` when the pick ends without one; `observe` clears it for the other
    /// player.
    pub(in crate::kernel) selected: Counts,
}

impl Own {
    const EMPTY: Own = Own {
        hand: Counts([0; MAX_KINDS]),
        hand_seen: Counts([0; MAX_KINDS]),
        deck: Deck::EMPTY,
        discard: Counts([0; MAX_KINDS]),
        discard_seen: Counts([0; MAX_KINDS]),
        discard_top: None,
        tavern: Counts([0; MAX_KINDS]),
        island: Counts([0; MAX_KINDS]),
        village: Counts([0; MAX_KINDS]),
        village_seen: Counts([0; MAX_KINDS]),
        stranded: Counts([0; MAX_KINDS]),
        stranded_seen: Counts([0; MAX_KINDS]),
        aside: Counts([0; MAX_KINDS]),
        possessed_trash: Counts([0; MAX_KINDS]),
        drawn_seen: Seen::NOBODY,
        selected: Counts([0; MAX_KINDS]),
    };

    /// `t` is now the public top of the discard pile, so the other player knows one is there.
    fn show_top(&mut self, t: Slot) {
        self.discard_top = Some(t);
        if self.discard_seen.get(t) == 0 {
            self.discard_seen.add(t);
        }
    }

    /// Whether the top of the discard pile went with a `card` that has just left it: the move
    /// `named` the top itself, or no other card of its kind is left. The pile then has no top
    /// until `Zones::uncover`.
    fn lost_top(&mut self, card: Slot, named: bool) -> bool {
        let gone = self.discard_top == Some(card) && (named || self.discard.get(card) == 0);
        if gone {
            self.discard_top = None;
        }
        gone
    }
}

/// What a supply pile holds, and in which order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PileOrder {
    Uniform(Slot),
    /// Several kinds: the index of its `Column` in `Supply::columns`.
    Column(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Supply {
    /// Every card of every pile by kind, those of the columns included. Of a kind that lies face
    /// down in a column (`Column::hidden`), every copy that can be there: the ten Ruins of a game
    /// are out of fifty, and nobody knows which. `Zones::left_in_pile` counts the pile.
    counts: Counts,
    piles: Inline<Pile, 24>,
    /// One for each `PileOrder::Column`, at most one for each kingdom pile and the Ruins.
    columns: Inline<Column, 12>,
}

/// The cards of a pile of several kinds, from the bottom up. A card put back lies on top, so equal
/// kinds can lie apart. Only the top card can be bought, gained or named.
///
/// Both players may look through a split pile and the Castles (Dominion-Empires-Rules p.5). Of a
/// shuffled pile (Ruins, Knights) they see the top alone (Dominion-Rules-DarkAges p.3): the cards
/// under it lie face down, `hidden` of them, and which they are is stored nowhere. When the last
/// known card leaves, `Chance` turns the next one up out of `Supply::face_down`, as it fixes an
/// unknown position of a deck. A card put back covers a known one, so several can be known.
///
/// Loot will be such a pile with no card known at all, which nothing turns up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Column {
    /// The pile's kinds have neighbouring slots: `first`, the kind on top as the game starts and
    /// the pile's name (`Zones::pile_of`), to `last`.
    first: Slot,
    last: Slot,
    /// The cards both players know, over the `hidden` ones.
    cards: Inline<Slot, COLUMN_CAP>,
    hidden: u8,
}

/// Cards of a pile of several kinds: at most 16, four each of four kinds.
const COLUMN_CAP: usize = 16;

/// The value of an unused column. `Slot` has no `Default`, so that card code cannot make one.
impl Default for Column {
    fn default() -> Column {
        Column { first: Slot::FIRST, last: Slot::FIRST, cards: Inline::filled(Slot::FIRST), hidden: 0 }
    }
}

impl Column {
    fn holds(&self, k: Slot) -> bool {
        self.first <= k && k <= self.last
    }

    fn len(&self) -> usize {
        self.cards.len() + usize::from(self.hidden)
    }
}

impl Supply {
    /// The column that cards of kind `k` belong to, whether it holds one now or not.
    fn column_of(&mut self, k: Slot) -> Option<&mut Column> {
        self.columns.as_mut_slice().iter_mut().find(|c| c.holds(k))
    }

    /// Takes a card of kind `k` that can be had now: in a column, only the top one.
    fn take(&mut self, k: Slot) -> bool {
        if let Some(column) = self.column_of(k) {
            if column.cards.last() != Some(&k) {
                return false;
            }
            column.cards.pop_filled(Slot::FIRST);
        }
        self.counts.remove(k)
    }

    fn put(&mut self, k: Slot) {
        if let Some(column) = self.column_of(k) {
            column.cards.push(k);
        }
        self.counts.add(k);
    }

    /// Whether `p` is where a card of kind `k` goes back to.
    fn holds(&self, p: &Pile, k: Slot) -> bool {
        match p.order {
            PileOrder::Uniform(u) => u == k,
            PileOrder::Column(i) => self.columns.as_slice()[usize::from(i)].holds(k),
        }
    }

    /// Whether kind `k` is the one that can be had from `p` now.
    fn offers(&self, p: &Pile, k: Slot) -> bool {
        match p.order {
            PileOrder::Uniform(u) => u == k,
            PileOrder::Column(i) => self.columns.as_slice()[usize::from(i)].cards.last() == Some(&k),
        }
    }

    /// The cards of every pile: `counts`, less what it holds more of a column's kinds than lie in it.
    fn size(&self) -> u16 {
        let more = |c: &Column| {
            let kinds = (c.first.index()..=c.last.index()).filter_map(Slot::new);
            kinds.map(|k| u16::from(self.counts.get(k))).sum::<u16>() - c.len() as u16
        };
        self.counts.total() - self.columns.as_slice().iter().map(more).sum::<u16>()
    }

    fn emptied(&self, p: &Pile) -> bool {
        match p.order {
            PileOrder::Uniform(k) => self.counts.get(k) == 0,
            PileOrder::Column(i) => self.columns.as_slice()[usize::from(i)].len() == 0,
        }
    }

    /// The cards that the hidden ones of `column` are out of: those of its kinds that nobody has
    /// seen leave the pile and that do not lie face up in it.
    fn face_down(&self, column: &Column) -> Counts {
        let mut set = Counts::default();
        if column.hidden > 0 {
            for k in (column.first.index()..=column.last.index()).filter_map(Slot::new) {
                let shown = column.cards.as_slice().iter().filter(|&&c| c == k).count() as u8;
                set = set.with(k, self.counts.get(k) - shown);
            }
        }
        set
    }

    /// Turns up the next card of each shuffled pile whose last known card has left it.
    fn turn_up(&mut self, pick: &mut Picker<'_>) {
        for i in 0..self.columns.len() {
            let column = self.columns.as_slice()[i];
            if column.cards.len() == 0 && column.hidden > 0 {
                if let Some(k) = pick.pile(&self.face_down(&column)) {
                    let column = &mut self.columns.as_mut_slice()[i];
                    column.cards.push(k);
                    column.hidden -= 1;
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pile {
    order: PileOrder,
    in_supply: bool,
    tokens: [u8; 2],
}

/// The value of an unused entry of `Supply::piles`.
impl Default for Pile {
    fn default() -> Pile {
        Pile { order: PileOrder::Uniform(Slot::FIRST), in_supply: false, tokens: [0; 2] }
    }
}

/// A handle to a card in play. `gen` changes when the card leaves play, so an effect that
/// looks for "this" after the card moved finds nothing (the lose-track rule). Made only here:
/// card code cannot build one (B6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayRef {
    /// The record's index: a byte, which `IN_PLAY_CAP` fits, because the largest frames hold up to
    /// two handles (`FRAME_MAX`).
    ix: u8,
    gen: u8,
}

impl PlayRef {
    /// What an unused entry of a table holds.
    pub(in crate::kernel) const UNUSED: PlayRef = PlayRef { ix: 0, gen: 0 };
}

impl PlayRef {
    pub(crate) fn ix(self) -> usize {
        self.ix.into()
    }
}

/// In-play records. When every record is pinned, `enter_play` refuses the card (capacity
/// table, B4). 256 is a measured size (design document, the capacity of in-play records), below
/// the ceiling of 471 that the conservative rule of `tools/cards/capacity.py`
/// gives for the full game. The test `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity`
/// (`setup.rs`) fails when a card unit's row puts a legal kingdom over this.
pub(crate) const IN_PLAY_CAP: usize = 256;

/// No record, in `Played::by` and `Played::kept`.
const NO: u16 = u16::MAX;

/// The one stale handle of the observation's canonical form (`Zones::canonical_records`): every
/// handle that names no record becomes this one. The last index, so that it can be put in a
/// `HostSet`; a generation no record there reaches before 255 records have been played into
/// that index and left again, which needs all 256 records in play at once.
const STALE: PlayRef = PlayRef { ix: (IN_PLAY_CAP - 1) as u8, gen: u8::MAX };

/// The handles of the records `Zones::canonical_records` moved: the records that were live, and
/// for each, by its rank among them, its new index and the generation it had (`to`, the low 16
/// bits and the next 8, in the array that held the places), so that a handle names its record
/// after the move or none.
pub(crate) struct Relabel<'a> {
    live: HostSet,
    to: &'a [u64],
}

impl Relabel<'_> {
    /// `r` in the canonical form: the handle of the record it named, or `STALE`.
    pub(crate) fn handle(&self, r: PlayRef) -> PlayRef {
        let ix = r.ix();
        match self.index(ix as u16) {
            Some(to) if (self.to[self.live.rank(ix)] >> 16) as u8 == r.gen => PlayRef { ix: to as u8, gen: 0 },
            _ => STALE,
        }
    }

    /// The new index of the record `ix`, or that of `STALE` when it is not in play.
    pub(crate) fn index_of(&self, ix: u8) -> u8 {
        self.index(ix.into()).map_or(STALE.ix, |to| to as u8)
    }

    fn index(&self, ix: u16) -> Option<u16> {
        let ix = usize::from(ix);
        (ix < IN_PLAY_CAP && self.live.contains(ix)).then(|| self.to[self.live.rank(ix)] as u16)
    }
}

/// splitmix64's finalizer: the colours of `Zones::canonical_records`.
pub(in crate::kernel) fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `h` followed by `x`, in order.
fn fold(h: u64, x: u64) -> u64 {
    mix(h ^ mix(x))
}

/// Colour refinement of `Zones::canonical_records` over `by` and `kept`, in both directions,
/// until no record is told apart from another any more. `live` are the live indices ascending,
/// `old` their records, `color` their colours, all by work index. The colours of the last round
/// that told more records apart are kept: a round that tells none apart leaves them as they are.
fn refine_colors<const N: usize>(live: &[u16], old: &[Played], color: &mut [u64]) {
    let n = live.len();
    let work = |r: u16| if r == NO { NO } else { live.binary_search(&r).map_or(NO, |k| k as u16) };
    let mut links = [[NO; 2]; N];
    for (l, c) in links.iter_mut().zip(old) {
        *l = [work(c.by), work(c.kept)];
    }
    let links = &links[..n];
    let classes = |color: &[u64]| {
        let mut seen = [0u64; N];
        let seen = &mut seen[..n];
        seen.copy_from_slice(color);
        seen.sort_unstable();
        seen.windows(2).filter(|w| w[0] != w[1]).count()
    };
    let mut count = classes(color);
    for _ in 0..n {
        let mut pointed = [[0u64; 2]; N];
        for (k, l) in links.iter().enumerate() {
            for (side, &to) in l.iter().enumerate() {
                if to != NO {
                    let t = &mut pointed[to as usize][side];
                    *t = t.wrapping_add(mix(color[k]));
                }
            }
        }
        let mut next = [0u64; N];
        for (k, (l, c)) in links.iter().zip(old).enumerate() {
            // A link to a record not in play (none: `release` clears them) reads colour 0.
            let to = |r: u16, w: u16| match (r, w) {
                (NO, _) => 0,
                (_, NO) => fold(1, 0),
                (_, w) => fold(1, color[w as usize]),
            };
            let (by, kept) = (to(c.by, l[0]), to(c.kept, l[1]));
            next[k] = fold(fold(fold(fold(color[k], by), kept), pointed[k][0]), pointed[k][1]);
        }
        let more = classes(&next[..n]);
        if more == count {
            break;
        }
        color.copy_from_slice(&next[..n]);
        count = more;
    }
}

/// No `Default`: an unused record is `Played::EMPTY` with its own `gen`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Played {
    gen: u8,
    owner: Player,
    card: Slot,
    /// `keep` (G2), never derived from the frame stack: the record that leaves play no earlier
    /// than this one, the first to keep it, the Throne Room or Band of Misfits whose play put it
    /// into play. `NO` when none.
    by: u16,
    /// `keep`: the record this one leaves play no earlier than, when this one keeps a record that
    /// has `by` already: a Royal Carriage that replays it. Any number of Royal Carriages can keep
    /// one card (Dominion-Adventures-Rules p.14-15), each with its own `kept`, and none is lost.
    kept: u16,
}

impl Played {
    pub(crate) fn owner(&self) -> Player {
        self.owner
    }

    pub(crate) fn card(&self) -> Slot {
        self.card
    }

    pub(in crate::kernel) const EMPTY: Played =
        Played { gen: 0, owner: Player::P0, card: Slot::FIRST, by: NO, kept: NO };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct InPlay {
    cards: [Played; IN_PLAY_CAP],
    /// The records in use.
    live: HostSet,
    /// The records whose play is in progress, or whose after-play window is open.
    busy: HostSet,
    /// Test only: every entry into play settles each record `pinned` leaves free, so that the
    /// self-check's games test the rule, which a table this large never needs (`settle_eagerly`).
    #[cfg(test)]
    eager: bool,
    /// Cards in play that need no identity any more, per owner (F4).
    settled: [Counts; Player::COUNT],
    /// The first and last kind of the pile of several kinds whose cards go back to it from play
    /// (Reckless). `None` in a game without.
    ordered: Option<(Slot, Slot)>,
    /// The records of that pile's cards, first played first: the order they go back in. A record's
    /// index is not that order, because a play takes the lowest free one. Only these cards need a
    /// place and a pile has at most 16, so the list is smaller than a number in each record.
    order: Inline<u8, COLUMN_CAP>,
}

const _: () = assert!(IN_PLAY_CAP <= 1 << 8, "`PlayRef` and `InPlay::order` hold an index in a byte");

impl InPlay {
    fn keeps_order(&self, k: Slot) -> bool {
        self.ordered.is_some_and(|(first, last)| first <= k && k <= last)
    }
}

/// A set-aside card with identity: Way of the Mouse's card, Inheritance's card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Aside {
    pub(in crate::kernel) card: Slot,
    pub(in crate::kernel) owner: Option<Player>,
    pub(in crate::kernel) seen: Seen,
}

/// The value of an unused entry of `Zones::kept_aside`.
impl Default for Aside {
    fn default() -> Aside {
        Aside { card: Slot::FIRST, owner: None, seen: Seen::NOBODY }
    }
}

/// The cards one waiting effect of one player set aside: the player in the low bit, the number of
/// the effect above it. Which effects wait is public, so the group a card is in is too. A card
/// whose effects may all share one group takes a number of its own here (Haven: which of its
/// cards comes back first is its owner's choice, whichever play set it aside); one whose plays
/// each keep a group apart (Archive) takes a free number for each play, which its frame holds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Group(u8);

impl Group {
    const HAVEN: u8 = 0;

    pub(crate) const fn haven(p: Player) -> Group {
        Group(Self::HAVEN << 1 | p.0)
    }

    /// The group of number `n` of `p`; 0 is Haven's.
    const fn numbered(p: Player, n: u8) -> Group {
        Group(n << 1 | p.0)
    }

    /// Public: which effects wait is.
    pub(crate) fn number(self) -> u8 {
        self.0 >> 1
    }

    pub(crate) fn is_haven(self) -> bool {
        self.number() == Self::HAVEN
    }

    pub(crate) fn owner(self) -> Player {
        if self.0 & 1 == 0 {
            Player::P0
        } else {
            Player::P1
        }
    }
}

impl Own {
    /// The cards of a face-down place of this player whose order and grouping mean nothing, and
    /// the part of them the other player knows.
    fn face_down(&mut self, at: Loc) -> (&mut Counts, &mut Counts) {
        match at {
            Loc::VillageMat(_) => (&mut self.village, &mut self.village_seen),
            Loc::Stranded(_) => (&mut self.stranded, &mut self.stranded_seen),
            _ => unreachable!("{at:?} is no face-down mat"),
        }
    }
}

/// A card set aside face down until its group's effect returns it, with who has seen it. Whose
/// effect returns a card is public, so a player who had seen the one card of a group knows that it
/// returned. Which card of several returns is their owner's to know (`Zones::forget_waiting`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Waiting {
    pub(in crate::kernel) group: Group,
    pub(in crate::kernel) card: Cell,
}

/// The value of an unused entry of `Zones::waiting`.
impl Default for Waiting {
    fn default() -> Waiting {
        Waiting { group: Group(0), card: Cell::UNKNOWN }
    }
}

/// Most cards that wait set aside at once, both players' together (`Kingdom::waiting_bound`).
pub(crate) const WAITING_CAP: usize = 352;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Zones {
    pub(in crate::kernel) own: [Own; Player::COUNT],
    supply: Supply,
    trash: Counts,
    play: InPlay,
    /// Bounded by the rules: one Mouse card, one Inheritance card per player (capacity table).
    /// `Move::Inherit` does nothing when it is full.
    kept_aside: Inline<Aside, 4>,
    /// Kept in the order of its items, so that it is one value for one multiset.
    pub(in crate::kernel) waiting: Inline<Waiting, WAITING_CAP>,
}

/// A place a card can be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Loc {
    Hand(Player),
    /// The whole deck, for counts; for a move, the top position, which must be known.
    Deck(Player),
    /// The top `n` positions of the deck, for a set pick among cards the owner has looked at
    /// (The Sun's Gift): only known positions the owner has seen count. Fewer when the deck is
    /// shorter.
    DeckTop(Player, u8),
    Discard(Player),
    /// The discard pile, for a move of the very card on top of it (Vassal plays the card it has
    /// just discarded): that card goes, and not another of its kind. A card that something has
    /// covered since moves as from `Discard`.
    DiscardTop(Player),
    /// Cards `p` has in play, with or without an identity record.
    InPlay(Player),
    Tavern(Player),
    IslandMat(Player),
    VillageMat(Player),
    /// The cards a waiting effect set aside face down.
    Waiting(Group),
    /// The cards set aside face down that no effect brings back.
    Stranded(Player),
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
            | Loc::DiscardTop(p)
            | Loc::InPlay(p)
            | Loc::Tavern(p)
            | Loc::IslandMat(p)
            | Loc::VillageMat(p)
            | Loc::Stranded(p)
            | Loc::Aside(p)
            | Loc::PossessedTrash(p) => Some(p),
            Loc::Waiting(g) => Some(g.owner()),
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
/// `Step` that moves a card is one of these or an entry into play (`Zones::enter_play`);
/// `Zones::apply` is the one function that performs them. "Deck top" means the top position; a
/// known position keeps its seen mark when it moves. No verb shuffles by itself: the step that
/// needs `n` cards from a deck holding fewer applies `Shuffle` first, which fixes every
/// position left before putting the shuffled cards beneath them (module documentation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Move {
    /// Deck top to hand. Owner.
    Draw,
    /// Fixes the top `n` positions' kinds without moving them. Owner.
    Look(u8),
    /// A card in hand becomes seen by both; it stays. Public. One call marks at most one copy of
    /// the kind: the other player cannot tell a second showing from the same card shown again,
    /// and a mark is a lower bound of what the other player can prove. A verb that shows several
    /// copies of one kind at once needs a count; no M1 card has one.
    Reveal(Slot),
    /// Every card in hand becomes seen by both. Public.
    RevealHand,
    /// Deck top to the open set-aside group, face up. Public.
    RevealTop,
    /// The top `n` deck positions become seen by both; they stay. Public.
    RevealInPlace(u8),
    /// Deck top to hand, shown. Public.
    TopToHand,
    /// One card of this kind among the top `n`, which both players have seen, to hand. Public.
    ShownToHand(Slot, u8),
    /// Every card in the discard pile becomes seen by both. Public.
    RevealDiscard,
    /// The owner looks through the discard pile (Harbinger). Owner: it tells the owner nothing
    /// new, and in a possessed turn the possessor learns every card in it
    /// (Dominion-Alchemy-Rules p.5).
    LookDiscard,
    /// Supply to discard pile, hand or deck top. Public.
    Gain(Slot, GainTo),
    /// Trash to where the gain puts it. Public.
    GainFromTrash(Slot, GainTo),
    /// The card a move has just put at the first place, which everybody saw, to the second. Public.
    TakeMoved(Slot, Loc, Loc),
    /// A card in the discard pile, one of several that went there at once, becomes seen by both; it
    /// stays. Public. One call marks at most one copy, as `Reveal`.
    RevealDiscarded(Slot),
    /// Any zone to the trash. Public. In a possessed turn (`controller` is not `owner`), the
    /// owner's cards go to `Loc::PossessedTrash` instead (Dominion-Alchemy-Rules p.5); so for
    /// every verb that trashes.
    Trash(Slot, Loc),
    /// Hand or another zone to the owner's discard pile, one card. Public.
    Discard(Slot, Loc),
    /// Hand to deck top. Owner, always.
    Topdeck(Slot),
    /// Hand to deck top, shown on the way. Public (Bureaucrat).
    RevealTopdeck(Slot),
    /// Discard pile to deck top after a search. Owner; when the top of the pile went, everybody
    /// saw which card that was.
    DiscardToDeck(Slot),
    /// Discard pile to deck top, so many copies of a card the effect names, or those there are.
    /// Public. A new top, when the last of its kind went, is drawn once all have left: what lies on
    /// top in between is not shown.
    DiscardToDeckShown(Slot, u8),
    /// Discard pile to hand after a search. Public when `true`, the card revealed (Settlers'
    /// Copper); else the owner's (Mountain Village), and everybody sees which card it was only
    /// when the top of the pile went.
    DiscardToHand(Slot, bool),
    /// Hand to the open set-aside group. Public.
    SetAside(Slot),
    /// Hand to the Tavern mat (Miser's Copper). Public.
    ToTavern(Slot),
    /// A card of the open set-aside group to hand. Public.
    AsideToHand(Slot),
    /// The open set-aside group to deck top (Rabble). Owner; public when `true`, where the
    /// cards left leave no order to hide.
    AsideToDeck(Slot, bool),
    /// The `i`-th deck position from the top to the discard pile or the trash. Public.
    DiscardFromDeck(u8),
    TrashFromDeck(u8),
    /// The top positions whose bit is set (bit `i` is the `i`-th from the top), which both players
    /// have seen, to the discard pile at once. Public; the top is drawn by `Chance`.
    DiscardFromTop(u8),
    /// The owner fixes top position `at` of the cards put back at positions `at` to `end`, `end` not
    /// included: the nearest of them that the owner has seen and that is of the kind moves up to
    /// `at`. Owner: which card it was is hidden, so the other player forgets what each of those
    /// positions holds, also when the card was at `at` already.
    PlaceKnown(Slot, u8, u8),
    /// The owner's selected cards in one zone to the discard pile at once. TopOnly. Clears the
    /// selection. Does nothing over `Loc::Deck`, whose move takes only the top position: a pick
    /// among deck positions uses `Loc::DeckTop`, and no card selects from the whole deck.
    DiscardMany(Loc),
    /// The owner's selected cards in one zone to the trash at once. Public. Clears the
    /// selection. The trash windows open after all have moved, one per card
    /// (Dominion-Rules-DarkAges p.3, p.6). Does nothing over `Loc::Deck`, as `DiscardMany`.
    TrashMany(Loc),
    /// The cards of the open set-aside group whose slot bit is set (bit `i` is slot `i`), to the
    /// discard pile at once. The step computes the bits: all, or the kinds with a type for this
    /// player (`State::types_of`, Famine). Public: the cards were face up; the top is drawn by
    /// `Chance` as for TopOnly.
    DiscardAside(u64),
    /// The open set-aside group and every deck position become the deck's unknown positions.
    /// The group's cards were public; which position each took is hidden.
    ShuffleAsideIntoDeck,
    /// The owner's cards in the hand or the discard pile but the selected ones, and every deck
    /// position, become the deck's unknown positions. Owner: the others see how many stay, and of a
    /// discard pile that its top went, as when one card goes (`DiscardToDeck`). Clears the selection.
    ShuffleIntoDeck(Loc),
    /// The whole deck and discard pile to the hand. Owner: the other player's marks go with the cards.
    PilesToHand,
    /// The whole deck to the discard pile. Hidden; the new top is drawn by `Chance`.
    DeckToDiscard,
    /// Play to the Tavern mat, the discard pile, a pile, or the trash. Public.
    LeavePlay(PlayRef, Loc),
    /// The discard pile becomes the unknown part of the deck, beneath its other positions, which
    /// are fixed first (seen by nobody). Hidden.
    Shuffle,
    /// Clean-up: the hand and every card in play that does not stay, to the discard pile at
    /// once. The payload is the hosts of pending effects; what stays is `Zones::staying` of it.
    /// TopOnly, the top drawn from all the cards discarded (assumption, Q-0004). The whole hand
    /// goes, so the other player's marks on it move to the discard pile. The cards selected in the
    /// hand stay there (`Plan::keep_selected`); the others then leave one by one, and the other
    /// player no longer knows which of the cards seen before went. Takes the selection.
    Cleanup(HostSet),
    /// Clean-up: the owner's cards of this kind in play that do not stay, to their Supply pile
    /// (Reckless). The payload names the hosts as `Cleanup`'s does. Public.
    ReturnFromPlay(HostSet, Slot),
    /// Inheritance: a Supply card set aside for the game with the owner's Estate token. Public.
    Inherit(Slot),
    /// Hand to a face-up mat of the owner (Island). Public.
    ToMat(Slot, Loc),
    /// Deck top to the Native Village mat, face down. Owner.
    TopToVillage,
    /// The whole Native Village mat to hand. Owner: the other player's marks go with the cards.
    VillageToHand,
    /// Hand to a waiting effect's group, or among the cards none brings back, face down. Owner.
    SetAsideDown(Slot, Loc),
    /// From that group back to hand. Owner; a player who had seen the card knows it returned.
    Return(Slot, Group),
    /// Deck top to a waiting effect's group, face down. Owner.
    TopToWaiting(Group),
    /// The selected cards of `from`, the player's hand or cards in play, to a group, face down.
    /// Owner from hand; which cards left play is public.
    SelectedToWaiting(Loc, HostSet, Group),
    /// One card of a group to those no effect brings back. Owner, as `Return`.
    StrandOne(Slot, Group),
    /// Every card of a group to hand. Owner: the other player's marks go with the cards.
    ReturnGroup(Group),
    /// Every card of a group to those no effect brings back. Owner, as `ReturnGroup`.
    StrandGroup(Group),
    /// Looking at a face-down mat (`Own::face_down`), and at one card of a group: the player who controls a
    /// turn of their owner, whom the owner's right to look serves (`turn::look_face_down`). Owner.
    LookMat(Loc),
    LookWaiting(Slot, Group),
}

impl Move {
    /// Whether the move can take a card out of play before Clean-up does.
    pub(crate) fn leaves_play(self) -> bool {
        matches!(
            self,
            Move::LeavePlay(..)
                | Move::Cleanup(..)
                | Move::ReturnFromPlay(..)
                | Move::SelectedToWaiting(Loc::InPlay(_), ..)
                | Move::Trash(_, Loc::InPlay(_))
                | Move::Discard(_, Loc::InPlay(_))
                | Move::TrashMany(Loc::InPlay(_))
                | Move::DiscardMany(Loc::InPlay(_))
        )
    }

    /// Whether the move names cards by their place on top of the deck, as a card does with the
    /// ones it is looking at.
    pub(crate) fn names_the_top(self) -> bool {
        matches!(
            self,
            Move::DiscardFromDeck(_)
                | Move::DiscardFromTop(_)
                | Move::TrashFromDeck(_)
                | Move::TopToHand
                | Move::ShownToHand(..)
                | Move::PlaceKnown(..)
                | Move::Trash(_, Loc::DeckTop(..))
                | Move::Discard(_, Loc::DeckTop(..))
                | Move::TrashMany(Loc::DeckTop(..))
                | Move::DiscardMany(Loc::DeckTop(..))
        )
    }

    pub(crate) fn vis(self) -> Vis {
        match self {
            Move::SelectedToWaiting(Loc::InPlay(_), ..) => Vis::Public,
            Move::Draw
            | Move::Look(_)
            | Move::LookDiscard
            | Move::Topdeck(_)
            | Move::DiscardToDeck(_)
            | Move::DiscardToHand(_, false)
            | Move::PlaceKnown(..)
            | Move::TopToVillage
            | Move::VillageToHand
            | Move::SetAsideDown(..)
            | Move::Return(..)
            | Move::StrandOne(..)
            | Move::TopToWaiting(_)
            | Move::SelectedToWaiting(..)
            | Move::ReturnGroup(_)
            | Move::StrandGroup(_)
            | Move::AsideToDeck(_, false)
            | Move::LookMat(_)
            | Move::PilesToHand
            | Move::ShuffleIntoDeck(_)
            | Move::LookWaiting(..) => Vis::Owner,
            Move::DiscardMany(_) | Move::Cleanup(_) => Vis::TopOnly,
            Move::DeckToDiscard | Move::Shuffle | Move::ShuffleAsideIntoDeck => Vis::Hidden,
            Move::Reveal(_)
            | Move::RevealHand
            | Move::RevealTop
            | Move::RevealInPlace(_)
            | Move::TopToHand
            | Move::ShownToHand(..)
            | Move::RevealDiscard
            | Move::Gain(..)
            | Move::GainFromTrash(..)
            | Move::TakeMoved(..)
            | Move::RevealDiscarded(_)
            | Move::Trash(..)
            | Move::Discard(..)
            | Move::RevealTopdeck(_)
            | Move::DiscardToDeckShown(..)
            | Move::DiscardToHand(_, true)
            | Move::SetAside(_)
            | Move::ToTavern(_)
            | Move::AsideToHand(_)
            | Move::AsideToDeck(_, true)
            | Move::DiscardFromDeck(_)
            | Move::DiscardFromTop(_)
            | Move::TrashFromDeck(_)
            | Move::TrashMany(_)
            | Move::DiscardAside(_)
            | Move::LeavePlay(..)
            | Move::ReturnFromPlay(..)
            | Move::Inherit(_)
            | Move::ToMat(..) => Vis::Public,
        }
    }
}

/// Who learns the card a move carries: everybody, the owner and whoever controls the owner's
/// turn, or nobody. A TopOnly move shows its top card to both and moves the rest as Owner.
fn learners(vis: Vis, owner: Player, controller: Player) -> Seen {
    match vis {
        Vis::Public => Seen::BOTH,
        Vis::Owner | Vis::TopOnly => Seen::only(owner).and(Seen::only(controller)),
        Vis::Hidden => Seen::NOBODY,
    }
}

/// Takes one card out of a multiset whose order nobody knows, as `Chance` decides. A pick that
/// names a kind the set lacks (a source that kept a `DrawPick` from an earlier event) takes the
/// lowest kind the set holds.
struct Picker<'a> {
    kinds: &'a KindTable,
    chance: &'a mut dyn Chance,
}

impl Picker<'_> {
    /// A kind of `set`, which stays in the set; `None` for an empty set, without asking.
    fn peek(&mut self, player: Player, kind: DrawKind, set: &Counts) -> Option<Slot> {
        let (first, _) = set.iter().next()?;
        let pick = self.chance.card(&DrawEvent { player, kind, kinds: self.kinds, pool: set }).0;
        Some(if set.get(pick) > 0 { pick } else { first })
    }

    /// The card shown on top of a discard pile, out of `set`, which keeps it.
    fn top(&mut self, player: Player, set: &Counts) -> Option<Slot> {
        self.peek(player, DrawKind::Top, set)
    }

    /// The next card of a shuffled Supply pile, out of `set`, turned up for both players.
    fn pile(&mut self, set: &Counts) -> Option<Slot> {
        let k = self.peek(Player::P0, DrawKind::Pile, set)?;
        if let Some(j) = self.chance.journal() {
            j.turned_up(self.kinds.id_of(k));
        }
        Some(k)
    }

    /// The card of a deck position, out of the deck's unknown cards.
    fn take(&mut self, player: Player, set: &mut Counts) -> Option<Slot> {
        let s = self.peek(player, DrawKind::Deck, set)?;
        set.remove(s);
        Some(s)
    }
}

/// What one move did, as `perform` knows it: the whole number of cards (a deck, a hand or a
/// discard pile can hold more than 255) and the card that decides what a later step sees.
/// The journal reads the number; `apply` hands the engine the narrower `Outcome`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Done {
    pub(crate) moved: u16,
    pub(crate) card: Option<Slot>,
}

impl Done {
    /// The `Outcome` the engine reads. Its `moved` saturates at 255.
    fn outcome(self) -> Outcome {
        Outcome { moved: u8::try_from(self.moved).unwrap_or(u8::MAX), card: self.card, ..Outcome::default() }
    }
}

const NONE: Done = Done { moved: 0, card: None };

fn did(moved: u16, card: Option<Slot>) -> Done {
    Done { moved, card }
}

#[cfg(test)]
const NOTHING: Outcome = Outcome { moved: 0, card: None, by: crate::turn::By::effect(Player::P0), play: None };

#[cfg(test)]
fn outcome(moved: u16, card: Option<Slot>) -> Outcome {
    did(moved, card).outcome()
}

/// Where a trashed card of `from_owner` goes: the trash, or in a possessed turn the possessed
/// player's set-aside pile (Dominion-Alchemy-Rules p.5). By the Japanese Dominion wiki's page for
/// Possession the card is trashed and then set aside, an on-trash effect the possessor orders
/// with the others. Setting it aside in the move, before the Trash window opens, gives the same
/// game: an effect that takes the card out of the trash asks the possessor whether it does so first
/// (`Fired::set_aside`: Fortress; later Lich).
fn trash_for(owner: Player, controller: Player, from_owner: Option<Player>) -> Loc {
    if controller != owner && from_owner == Some(owner) {
        Loc::PossessedTrash(owner)
    } else {
        Loc::Trash
    }
}

// Indexing in both `impl Zones` blocks is by a `Player` (0 or 1: only `P0`, `P1` and `other`
// make one), by a `Slot` (below `MAX_KINDS`, ids.rs), by a deck index below `len` (at most
// `DECK_CAP`, see `impl Deck`), or by a record index below `IN_PLAY_CAP` (from `live`, `bits`, or a
// search of the records). Each is within the array it indexes.
impl Zones {
    /// The zones at the start of a game: `supply` in the Supply, each player's `decks` as an
    /// unknown deck. `None` when the game would hold more than `DECK_CAP` cards, or more than 255
    /// of one kind: then no zone can overflow, because moves conserve cards. Piles and the cards
    /// set aside for the game are setup's to add.
    pub(in crate::kernel) fn new(supply: Counts, decks: [Counts; Player::COUNT]) -> Option<Zones> {
        let mut per_kind = [0u16; MAX_KINDS];
        for c in decks.iter().chain([&supply]) {
            for (s, n) in c.iter() {
                per_kind[s.index()] += n as u16;
            }
        }
        if per_kind.iter().sum::<u16>() as usize > DECK_CAP || per_kind.iter().any(|&n| n > u8::MAX as u16) {
            return None;
        }
        let mut z = Zones {
            own: [Own::EMPTY; Player::COUNT],
            supply: Supply { counts: supply, piles: Inline::default(), columns: Inline::default() },
            trash: Counts::default(),
            play: InPlay {
                cards: [Played::EMPTY; IN_PLAY_CAP],
                live: HostSet::EMPTY,
                busy: HostSet::EMPTY,
                #[cfg(test)]
                eager: false,
                settled: [Counts::default(); Player::COUNT],
                ordered: None,
                order: Inline::default(),
            },
            kept_aside: Inline::default(),
            waiting: Inline::default(),
        };
        for (own, deck) in z.own.iter_mut().zip(decks) {
            own.deck.pool = deck;
            own.deck.len = deck.total();
        }
        Some(z)
    }

    /// Performs one move for `owner` and updates seen marks and the public discard top as the
    /// module documentation says. `controller` is whoever makes `owner`'s decisions in this
    /// turn: `owner`, except for the possessed player's moves in a possessed turn, where it is
    /// the possessor, who learns what `owner` learns. `kinds` names the slots for `Chance`.
    pub(crate) fn apply(
        &mut self,
        kinds: &KindTable,
        owner: Player,
        controller: Player,
        m: Move,
        chance: &mut dyn Chance,
    ) -> Outcome {
        if !chance.journal().is_some_and(|j| j.keeps_moves()) {
            return self.perform(kinds, owner, controller, m, chance).outcome();
        }
        let before = (self.own[owner.index()], self.trash);
        let out = self.perform(kinds, owner, controller, m, chance);
        if let Some(j) = chance.journal() {
            let after = (&self.own[owner.index()], &self.trash);
            j.moved(kinds, owner, controller, m, out, (&before.0, &before.1), after);
        }
        out.outcome()
    }

    /// `apply` without the journal.
    fn perform(
        &mut self,
        kinds: &KindTable,
        owner: Player,
        controller: Player,
        m: Move,
        chance: &mut dyn Chance,
    ) -> Done {
        let pick = &mut Picker { kinds, chance };
        let l = learners(m.vis(), owner, controller);
        let p = owner;
        match m {
            Move::Draw => {
                let deck = &mut self.own[p.index()].deck;
                let Some(ix) = deck.at(0) else { return NONE };
                let Some((card, knows)) = deck.fix(ix, l, pick, p) else { return NONE };
                deck.remove(ix);
                self.put(Loc::Hand(p), card, knows);
                self.own[p.index()].drawn_seen = knows;
                did(1, Some(card))
            }
            Move::Look(n) => self.look(p, n, l, pick),
            Move::Reveal(card) => {
                let o = &mut self.own[p.index()];
                if o.hand.get(card) == 0 {
                    return NONE;
                }
                if o.hand_seen.get(card) == 0 {
                    o.hand_seen.add(card);
                }
                did(1, Some(card))
            }
            Move::RevealHand => {
                let o = &mut self.own[p.index()];
                o.hand_seen = o.hand;
                did(o.hand.total(), None)
            }
            Move::RevealTop => self.from_deck(p, 0, Loc::Aside(p), l, pick),
            Move::RevealInPlace(n) => self.look(p, n, l, pick),
            Move::TopToHand => self.from_deck(p, 0, Loc::Hand(p), l, pick),
            Move::ShownToHand(card, n) => match self.shown_at(p, card, n) {
                Some(i) => self.from_deck(p, i, Loc::Hand(p), l, pick),
                None => NONE,
            },
            Move::RevealDiscard => {
                let o = &mut self.own[p.index()];
                o.discard_seen = o.discard;
                did(o.discard.total(), None)
            }
            Move::LookDiscard => {
                let o = &mut self.own[p.index()];
                if l.by(p.other()) {
                    o.discard_seen = o.discard;
                }
                did(o.discard.total(), None)
            }
            Move::Gain(card, to) | Move::GainFromTrash(card, to) => {
                let to = match to {
                    GainTo::Discard => Loc::Discard(p),
                    GainTo::Hand => Loc::Hand(p),
                    GainTo::DeckTop => Loc::Deck(p),
                };
                let from = if matches!(m, Move::Gain(..)) { Loc::Supply } else { Loc::Trash };
                self.mv(from, card, to, l, pick)
            }
            Move::TakeMoved(card, from, to) => self.mv(from, card, to, l, pick),
            Move::RevealDiscarded(card) => {
                let o = &mut self.own[p.index()];
                if o.discard.get(card) == 0 {
                    return NONE;
                }
                if o.discard_seen.get(card) == 0 {
                    o.discard_seen.add(card);
                }
                did(1, Some(card))
            }
            Move::Trash(card, from) => self.mv(from, card, trash_for(p, controller, from.owner()), l, pick),
            Move::Discard(card, from) => self.mv(from, card, Loc::Discard(p), l, pick),
            Move::Topdeck(card) | Move::RevealTopdeck(card) => self.mv(Loc::Hand(p), card, Loc::Deck(p), l, pick),
            Move::DiscardToDeck(card) => self.mv(Loc::Discard(p), card, Loc::Deck(p), l, pick),
            Move::DiscardToDeckShown(card, n) => self.discard_to_deck_shown(p, card, n, pick),
            Move::DiscardToHand(card, _) => self.mv(Loc::Discard(p), card, Loc::Hand(p), l, pick),
            Move::SetAside(card) => self.mv(Loc::Hand(p), card, Loc::Aside(p), l, pick),
            Move::ToTavern(card) => self.mv(Loc::Hand(p), card, Loc::Tavern(p), l, pick),
            Move::AsideToHand(card) => self.mv(Loc::Aside(p), card, Loc::Hand(p), l, pick),
            // The group is face up, so `take` says both know the card; its new place is known
            // to `l` alone.
            Move::AsideToDeck(card, _) => {
                if !self.has_room(Loc::Deck(p)) || self.take(Loc::Aside(p), card, l).is_none() {
                    return NONE;
                }
                self.put(Loc::Deck(p), card, l);
                did(1, Some(card))
            }
            Move::DiscardFromDeck(i) => self.from_deck(p, i as usize, Loc::Discard(p), l, pick),
            Move::TrashFromDeck(i) => self.from_deck(p, i as usize, trash_for(p, controller, Some(p)), l, pick),
            Move::DiscardFromTop(positions) => self.discard_from_top(p, positions, l, pick),
            Move::PlaceKnown(card, at, end) => self.place_known(p, card, at as usize, end as usize, l),
            Move::DiscardMany(from) => self.many(p, from, Loc::Discard(p), l, pick),
            Move::TrashMany(from) => self.many(p, from, trash_for(p, controller, from.owner()), l, pick),
            Move::DiscardAside(mask) => self.discard_aside(p, mask, pick),
            Move::ShuffleAsideIntoDeck => self.shuffle_aside_into_deck(p),
            Move::ShuffleIntoDeck(from) => self.shuffle_into_deck(p, from, l, pick),
            Move::PilesToHand => self.piles_to_hand(p, l),
            Move::DeckToDiscard => self.deck_to_discard(p, pick),
            Move::LeavePlay(r, to) => {
                let Some(ix) = self.live(r) else { return NONE };
                if !self.has_room(to) {
                    return NONE;
                }
                let rec = self.play.cards[ix];
                self.release(ix);
                let to = if to == Loc::Trash { trash_for(p, controller, Some(rec.owner)) } else { to };
                self.put(to, rec.card, Seen::BOTH);
                did(1, Some(rec.card))
            }
            Move::Shuffle => self.shuffle(p, pick),
            Move::Cleanup(hosts) => self.cleanup(p, hosts, l, pick),
            Move::ReturnFromPlay(hosts, card) => self.return_from_play(p, hosts, card),
            Move::Inherit(card) => {
                if self.kept_aside.is_full() || !self.supply.take(card) {
                    return NONE;
                }
                self.uncover(Loc::Supply, pick);
                // Not full, checked above.
                self.kept_aside.push(Aside { card, owner: Some(p), seen: Seen::BOTH });
                did(1, Some(card))
            }
            Move::ToMat(card, mat) => self.mv(Loc::Hand(p), card, mat, l, pick),
            Move::TopToVillage => self.from_deck(p, 0, Loc::VillageMat(p), l, pick),
            Move::VillageToHand => {
                let o = &mut self.own[p.index()];
                let (mat, seen) = (core::mem::take(&mut o.village), core::mem::take(&mut o.village_seen));
                o.hand.add_all(&mat);
                o.hand_seen.add_all(if l.by(p.other()) { &mat } else { &seen });
                did(mat.total(), None)
            }
            Move::SetAsideDown(card, to) => self.mv(Loc::Hand(p), card, to, l, pick),
            Move::Return(card, group) | Move::StrandOne(card, group) => {
                let at = Loc::Waiting(group);
                let to = if matches!(m, Move::Return(..)) { Loc::Hand(p) } else { Loc::Stranded(p) };
                // When every card there is of this kind and seen, the one that leaves is known.
                let told = self.waiting_in(group).all(|(k, seen)| k == card && seen.by(p.other()));
                if !l.by(p.other()) && !told && self.count(at, card) > 0 {
                    self.forget_waiting(group, p.other());
                }
                self.mv(at, card, to, l, pick)
            }
            Move::TopToWaiting(group) => self.from_deck(p, 0, Loc::Waiting(group), l, pick),
            Move::SelectedToWaiting(from, hosts, group) => {
                if let Loc::InPlay(_) = from {
                    self.settle_leaving(p, hosts);
                }
                self.many(p, from, Loc::Waiting(group), l, pick)
            }
            Move::ReturnGroup(group) => self.empty_group(group, Loc::Hand(p), l, pick),
            Move::StrandGroup(group) => self.empty_group(group, Loc::Stranded(p), l, pick),
            Move::LookMat(at) => {
                let (mat, seen) = self.own[p.index()].face_down(at);
                if l.by(p.other()) {
                    *seen = *mat;
                }
                did(mat.total(), None)
            }
            Move::LookWaiting(card, group) => match self.take(Loc::Waiting(group), card, Seen::NOBODY) {
                Some(seen) => {
                    self.put(Loc::Waiting(group), card, seen.and(l));
                    did(1, Some(card))
                }
                None => NONE,
            },
        }
    }

    /// Whether the deck is empty, so the draw step must shuffle first. A shuffle is a step a
    /// later card can react to (G1). For a verb that needs `n` cards from a deck holding fewer,
    /// the step applies `Move::Shuffle`, which fixes every position left and puts the shuffled
    /// cards beneath them, then runs the verb on `n` cards (module documentation,
    /// Dominion2nd p.8).
    #[cfg(test)]
    pub(crate) fn deck_empty(&self, owner: Player) -> bool {
        self.own[owner.index()].deck.len == 0
    }

    /// Runs `f` with the top `n` cards of `owner`'s deck lifted off it, and puts them back on top.
    pub(crate) fn beneath<R>(&mut self, owner: Player, n: usize, f: impl FnOnce(&mut Zones) -> R) -> R {
        let deck = &mut self.own[owner.index()].deck;
        let from = deck.len().saturating_sub(n);
        let lifted = deck.cells()[from..].to_vec();
        for ix in (from..deck.len()).rev() {
            deck.remove(ix);
        }
        let out = f(self);
        for c in lifted {
            // Moves conserve cards, so there is room for the ones that were there.
            let _ = self.own[owner.index()].deck.push(c);
        }
        out
    }

    /// The top two cards of `owner`'s deck trade places, each with who has seen it.
    pub(crate) fn swap_top(&mut self, owner: Player) {
        let deck = &mut self.own[owner.index()].deck;
        if let (Some(a), Some(b)) = (deck.at(0), deck.at(1)) {
            deck.cells.swap(a, b);
        }
    }

    /// The `i`-th card from the top of `owner`'s deck, when `owner` has seen it. A position
    /// fixed by a shuffle and seen by nobody is not shown.
    pub(crate) fn known_top(&self, owner: Player, i: u8) -> Option<Slot> {
        let deck = &self.own[owner.index()].deck;
        let at = deck.at(i as usize)?;
        deck.cells[at].card().filter(|&(_, seen)| seen.by(owner)).map(|(card, _)| card)
    }

    /// Moves a card from a zone into play with an identity record and returns its handle; the
    /// record is busy until `set_busy` clears it. When every record is in use, first settles one
    /// that needs no identity (F4); `pending_hosts` are the hosts of pending effects, which keep
    /// theirs. `None`, and no change, when the card is not at `from` or every record is pinned
    /// (capacity table).
    pub(crate) fn enter_play(
        &mut self,
        kinds: &KindTable,
        owner: Player,
        card: Slot,
        from: Loc,
        pending_hosts: HostSet,
        chance: &mut dyn Chance,
    ) -> Option<PlayRef> {
        let (ix, settle) = match (0..IN_PLAY_CAP).find(|&ix| !self.play.live.contains(ix)) {
            Some(ix) => (ix, false),
            None => (self.settleable(pending_hosts)?, true),
        };
        let pick = &mut Picker { kinds, chance };
        self.take(from, card, Seen::BOTH)?;
        self.uncover(from, pick);
        if settle {
            self.settle(ix);
        }
        #[cfg(test)]
        if self.play.eager {
            self.play.live.minus(self.pinned(pending_hosts)).iter().for_each(|i| self.settle(i));
        }
        let gen = self.play.cards[ix].gen;
        self.play.cards[ix] = Played { gen, owner, card, ..Played::EMPTY };
        self.play.live.insert(ix);
        self.play.busy.insert(ix);
        if self.play.keeps_order(card) {
            self.play.order.push(ix as u8);
        }
        if let Some(j) = chance.journal() {
            j.played(owner, kinds.id_of(card));
        }
        Some(PlayRef { ix: ix as u8, gen })
    }

    /// A play of `r` is in progress or its after-play window is open (`true`), or neither.
    pub(in crate::kernel) fn set_busy(&mut self, r: PlayRef, busy: bool) {
        if let Some(ix) = self.live(r) {
            if busy {
                self.play.busy.insert(ix);
            } else {
                self.play.busy.remove(ix);
            }
        }
    }

    /// `host` leaves play no earlier than `r` (G2): `r`'s `by` when free, else `host`'s `kept`.
    /// A record enters play once, by one play, so a card that plays cards fills the `by` of each
    /// (a Throne Room played twice keeps two); a card that keeps a card already kept replays it,
    /// once per record (Royal Carriage), and fills its own `kept`.
    ///
    /// When both are taken, the keeper `r` has moves to its own `kept` and leaves `by` to `host`: a
    /// Specialist played twice, each of its two cards called upon by a Royal Carriage before it
    /// plays them again. Of the keepers of one card only one keeps others (the card that played it),
    /// so the one that moves has room.
    ///
    /// The assertion fires when it has none. No game of the cards on the tree reaches it:
    /// - `Step::Play` (`turn.rs`) calls it on the record `enter_play` has just returned. That
    ///   record is `Played::EMPTY` with its own `gen` and no keeper, and the handle goes to no
    ///   one else before the call, so the first branch runs and `by` fills.
    /// - `Step::Replay` calls it with `host` a called Royal Carriage or a Specialist. A Carriage
    ///   replays one card: a Reserve is called once, from the Tavern mat, and each call is a
    ///   record of its own, so its `kept` is free. A Specialist replays a card it played itself,
    ///   which has no keeper but the Carriages called on it; the move above makes room for a second one.
    ///   A later card that replays two records it did not play widens `kept`, which the assertion says.
    ///
    /// The tests `a_record_kept_by_a_throne_room_is_replayed_by_each_record_that_keeps_it` and
    /// `a_record_that_replays_two_records_with_keepers_stops_the_game` build the nearest case,
    /// and `the_deepest_chain_reaches_the_stack_bound` (`setup.rs`) runs the chains of the deepest cards.
    pub(crate) fn keep(&mut self, r: PlayRef, host: PlayRef) {
        let (Some(ix), Some(h)) = (self.live(r), self.live(host)) else { return };
        let [r, host] = [ix, h].map(|i| &self.play.cards[i]);
        if r.by == h as u16 || host.kept == ix as u16 {
            return;
        }
        if r.by == NO {
            self.play.cards[ix].by = h as u16;
        } else {
            let (keeper, full) = (r.by, host.kept != NO);
            if full {
                let first = &mut self.play.cards[keeper as usize];
                assert_eq!(first.kept, NO, "two records each keep two that have a keeper: see Played::kept");
                first.kept = ix as u16;
                self.play.cards[ix].by = h as u16;
            } else {
                self.play.cards[h].kept = ix as u16;
            }
        }
    }

    /// `None` when the card has left play since `r` was taken.
    pub(crate) fn find(&self, r: PlayRef) -> Option<&Played> {
        self.live(r).map(|ix| &self.play.cards[ix])
    }

    /// Clean-up: the cards that stay. A card stays if a pending effect names it as a host, or if
    /// it played a host directly (it keeps that host, `keep`). One step, not a closure: a
    /// Throne Room that played the Throne Room that played a Caravan is discarded (Seaside2nd
    /// p.3 names the card that played the Duration card; the supplied page on the 2019 rule
    /// changes says so of a Throne Room that played another card). Every host today is the
    /// Duration card itself. By the supplied page on the February 2025 errata, no current card
    /// plays a Duration card without it entering play (Band of Misfits, Overlord, Inheritance
    /// and Way of the Mouse name non-Duration cards; Necromancer and Captain already did), so a
    /// card never hosts the effect of a Duration card it did not play, and this one-step rule
    /// needs no mark on the pending entry. Read from the pages; Inheritance and Way of the Mouse
    /// run, and setup refuses the other cards (`NotRunYet`). What a card that has left play set up or
    /// repeated is out of `hosts` by then (`turn::lose_lasting`).
    pub(crate) fn staying(&self, hosts: HostSet) -> HostSet {
        let hosts = hosts.and(self.play.live);
        let mut stay = hosts;
        for ix in self.play.live.iter() {
            let c = &self.play.cards[ix];
            if c.kept != NO && hosts.contains(c.kept as usize) {
                stay.insert(ix);
            }
            if c.by != NO && hosts.contains(ix) {
                stay.insert(c.by as usize);
            }
        }
        stay.and(self.play.live)
    }

    pub(crate) fn count(&self, at: Loc, card: Slot) -> u8 {
        let n = match at {
            Loc::Hand(p) => self.own[p.index()].hand.get(card) as u16,
            Loc::Deck(p) => {
                let deck = &self.own[p.index()].deck;
                deck.pool.get(card) as u16
                    + deck.cells().iter().filter(|c| matches!(c.card(), Some((k, _)) if k == card)).count() as u16
            }
            Loc::DeckTop(p, n) => self.deck_top(p, n).get(card) as u16,
            Loc::Discard(p) | Loc::DiscardTop(p) => self.own[p.index()].discard.get(card) as u16,
            Loc::InPlay(p) => self.in_play(p).get(card) as u16,
            Loc::Tavern(p) => self.own[p.index()].tavern.get(card) as u16,
            Loc::IslandMat(p) => self.own[p.index()].island.get(card) as u16,
            Loc::VillageMat(p) => self.own[p.index()].village.get(card) as u16,
            Loc::Stranded(p) => self.own[p.index()].stranded.get(card) as u16,
            Loc::Waiting(g) => self.count_waiting(g, card) as u16,
            Loc::Aside(p) => self.own[p.index()].aside.get(card) as u16,
            Loc::PossessedTrash(p) => self.own[p.index()].possessed_trash.get(card) as u16,
            Loc::Supply => self.supply.counts.get(card) as u16,
            Loc::Trash => self.trash.get(card) as u16,
        };
        u8::try_from(n).unwrap_or(u8::MAX)
    }

    /// `count(at, k)` of every kind `k` at once.
    pub(in crate::kernel) fn counts(&self, at: Loc) -> Counts {
        match at {
            Loc::Hand(p) => self.own[p.index()].hand,
            Loc::Discard(p) | Loc::DiscardTop(p) => self.own[p.index()].discard,
            Loc::InPlay(p) => self.in_play(p),
            Loc::Tavern(p) => self.own[p.index()].tavern,
            Loc::IslandMat(p) => self.own[p.index()].island,
            Loc::VillageMat(p) => self.own[p.index()].village,
            Loc::Stranded(p) => self.own[p.index()].stranded,
            Loc::Aside(p) => self.own[p.index()].aside,
            Loc::PossessedTrash(p) => self.own[p.index()].possessed_trash,
            Loc::Supply => self.supply.counts,
            Loc::Trash => self.trash,
            Loc::Deck(_) | Loc::DeckTop(..) | Loc::Waiting(_) => {
                Slot::all().fold(Counts::default(), |c, k| c.with(k, self.count(at, k)))
            }
        }
    }

    pub(crate) fn size(&self, at: Loc) -> u16 {
        match at {
            Loc::Hand(p) => self.own[p.index()].hand.total(),
            Loc::Deck(p) => self.own[p.index()].deck.len,
            Loc::DeckTop(p, n) => self.deck_top(p, n).total(),
            Loc::Discard(p) | Loc::DiscardTop(p) => self.own[p.index()].discard.total(),
            Loc::InPlay(p) => self.in_play(p).total(),
            Loc::Tavern(p) => self.own[p.index()].tavern.total(),
            Loc::IslandMat(p) => self.own[p.index()].island.total(),
            Loc::VillageMat(p) => self.own[p.index()].village.total(),
            Loc::Stranded(p) => self.own[p.index()].stranded.total(),
            Loc::Waiting(g) => self.waiting_in(g).count() as u16,
            Loc::Aside(p) => self.own[p.index()].aside.total(),
            Loc::PossessedTrash(p) => self.own[p.index()].possessed_trash.total(),
            Loc::Supply => self.supply.size(),
            Loc::Trash => self.trash.total(),
        }
    }

    /// Kinds present in `at` and not yet selected, ascending by slot, from `floor`.
    pub(crate) fn kinds_in(&self, at: Loc, floor: Slot, f: &mut dyn FnMut(Slot)) {
        let selected = at.owner().map(|p| &self.own[p.index()].selected);
        for card in Slot::all().filter(|&s| s >= floor) {
            if self.count(at, card) > selected.map_or(0, |c| c.get(card)) {
                f(card);
            }
        }
    }

    /// Marks one card of `card` in `at` as selected by the set pick in progress. Nothing when
    /// every such card is already selected, or `at` belongs to no player.
    pub(crate) fn select(&mut self, at: Loc, card: Slot) {
        if let (Some(p), true) = (at.owner(), self.unselected(at, card) > 0) {
            self.own[p.index()].selected.add(card);
        }
    }

    pub(crate) fn selected(&self, p: Player) -> &Counts {
        &self.own[p.index()].selected
    }

    /// Ends `p`'s set pick when its window closes without a bulk move taking the selection, so
    /// a later pick counts every card again.
    pub(in crate::kernel) fn clear_selected(&mut self, p: Player) {
        self.own[p.index()].selected = Counts::default();
    }

    /// Sum over every zone, per kind. Constant over a game; the selfcheck compares it with the
    /// setup totals after every step. A kind past 255, which `Zones::new` rules out, reads 255.
    pub(crate) fn census(&self) -> Counts {
        let mut sum = [0u16; MAX_KINDS];
        let mut add = |c: &Counts| {
            for (s, n) in c.iter() {
                sum[s.index()] += n as u16;
            }
        };
        for (p, o) in [Player::P0, Player::P1].into_iter().zip(&self.own) {
            for c in [&o.hand, &o.deck.contents(), &o.discard, &o.tavern, &o.aside, &o.possessed_trash] {
                add(c);
            }
            for c in [&o.island, &o.village, &o.stranded, &self.in_play(p)] {
                add(c);
            }
        }
        add(&self.supply.counts);
        add(&self.trash);
        for a in self.kept_aside.as_slice() {
            sum[a.card.index()] += 1;
        }
        for (card, _) in self.waiting.as_slice().iter().filter_map(|w| w.card.card()) {
            sum[card.index()] += 1;
        }
        let mut c = Counts::default();
        for (n, total) in c.0.iter_mut().zip(sum) {
            *n = u8::try_from(total).unwrap_or(u8::MAX);
        }
        c
    }

    /// Setup: the cards of these zones dealt out anew: each player's whole deck is `decks`, `trash`
    /// lies in the trash and the rest is in the Supply. `None` when a kind has too few copies, or
    /// with a card set aside for the game.
    pub(in crate::kernel) fn dealt_out(&self, decks: [Counts; Player::COUNT], trash: Counts) -> Option<Zones> {
        let all = self.census();
        let mut supply = Counts::default();
        for k in Slot::all() {
            let out = u16::from(decks[0].get(k)) + u16::from(decks[1].get(k)) + u16::from(trash.get(k));
            supply = supply.with(k, u8::try_from(u16::from(all.get(k)).checked_sub(out)?).ok()?);
        }
        let mut z = Zones::new(supply, decks).filter(|_| self.kept_aside.as_slice().is_empty())?;
        z.supply.piles = self.supply.piles;
        z.trash = trash;
        Some(z)
    }

    /// Setup: a pile of the Supply, or beside it when `in_supply` is false. At most 24 piles
    /// (capacity table), which setup checks before it adds them.
    pub(in crate::kernel) fn add_pile(&mut self, kind: Slot, in_supply: bool) {
        self.supply.piles.push(Pile { order: PileOrder::Uniform(kind), in_supply, tokens: [0; 2] });
    }

    /// Setup: Way of the Mouse's card, set aside for the game with no owner, seen by both
    /// players. It comes from no pile: the card is one of its kind outside this game's kingdom
    /// (Dominion-Menagerie-Rules p.14).
    pub(in crate::kernel) fn set_aside_for_game(&mut self, card: Slot) {
        self.kept_aside.push(Aside { card, owner: None, seen: Seen::BOTH });
    }

    /// The kept-aside records with no owner, by kind: Way of the Mouse's card. For the
    /// self-check's end check.
    pub(crate) fn unowned_aside(&self) -> Counts {
        let mut c = Counts::default();
        for a in self.kept_aside.as_slice().iter().filter(|a| a.owner.is_none()) {
            c.add(a.card);
        }
        c
    }

    /// Setup: a Supply pile of several kinds, whose cards `counts` holds already. `cards` is each
    /// kind from the top down with its copies; the kinds have neighbouring slots.
    pub(in crate::kernel) fn add_column(&mut self, cards: &[(Slot, u8)]) {
        let (first, last) = (cards[0].0, cards[cards.len() - 1].0);
        let mut column = Column { first, last, ..Column::default() };
        for &(k, n) in cards.iter().rev() {
            for _ in 0..n {
                column.cards.push(k);
            }
        }
        let order = PileOrder::Column(self.supply.columns.len() as u8);
        self.supply.columns.push(column);
        self.supply.piles.push(Pile { order, in_supply: true, tokens: [0; 2] });
    }

    /// Setup: a Supply pile of `cards` cards, shuffled and face down but for the top one, out of
    /// every copy `counts` holds of `kinds`, which have neighbouring slots. The first names the pile.
    pub(in crate::kernel) fn add_shuffled(
        &mut self,
        kinds: &KindTable,
        of: &[Slot],
        cards: u8,
        chance: &mut dyn Chance,
    ) {
        let order = PileOrder::Column(self.supply.columns.len() as u8);
        let column = Column { first: of[0], last: of[of.len() - 1], hidden: cards, ..Column::default() };
        self.supply.columns.push(column);
        self.supply.piles.push(Pile { order, in_supply: true, tokens: [0; 2] });
        self.supply.turn_up(&mut Picker { kinds, chance });
        if let Some(j) = chance.journal() {
            j.pile_laid();
        }
    }

    /// Setup: the cards of the pile that `pile` names go back to it from play (Reckless). Of a pile
    /// of several kinds the order of play is kept from now on.
    pub(in crate::kernel) fn returns_from_play(&mut self, pile: Slot) {
        self.play.ordered = self.supply.column_of(pile).map(|c| (c.first, c.last));
    }

    /// The cards in play that go back to a pile of several kinds, with their owners, first played
    /// first: a card played again keeps its first place.
    pub(crate) fn play_order(&self) -> impl Iterator<Item = (Player, Slot)> + '_ {
        self.play.order.as_slice().iter().map(|&ix| &self.play.cards[usize::from(ix)]).map(|c| (c.owner, c.card))
    }

    /// The first played of those that `p`'s Clean-up takes out of play.
    pub(in crate::kernel) fn first_to_return(&self, p: Player, hosts: HostSet) -> Option<Slot> {
        let leaving = self.leaving(p, hosts);
        let first = self.play.order.as_slice().iter().find(|&&ix| leaving.contains(usize::from(ix)))?;
        Some(self.play.cards[usize::from(*first)].card)
    }

    /// The first kind of each pile of several kinds, which names it, whatever is left of the pile.
    pub(crate) fn column_names(&self) -> impl Iterator<Item = Slot> + '_ {
        self.supply.columns.as_slice().iter().map(|c| c.first)
    }

    /// The kind that names the pile of `k`: `k` itself, or in a pile of several kinds the one on
    /// top as the game starts. What is on a pile (a Trait, Obelisk's choice) is kept by it.
    pub(crate) fn pile_of(&self, k: Slot) -> Slot {
        self.supply.columns.as_slice().iter().find(|c| c.holds(k)).map_or(k, |c| c.first)
    }

    /// The kinds of the pile that `pile` names, from the one lowest at setup up.
    pub(crate) fn kinds_of_pile(&self, pile: Slot) -> impl Iterator<Item = Slot> {
        let column = self.supply.columns.as_slice().iter().find(|c| c.holds(pile));
        let (first, last) = column.map_or((pile, pile), |c| (c.first, c.last));
        (first.index()..=last.index()).rev().filter_map(Slot::new)
    }

    /// The cards left in the pile that `k` belongs to, of every kind.
    pub(crate) fn left_in_pile(&self, k: Slot) -> usize {
        let column = self.supply.columns.as_slice().iter().find(|c| c.holds(k));
        column.map_or_else(|| usize::from(self.supply.counts.get(k)), Column::len)
    }

    /// How many cards lie face down in the pile that `k` belongs to, and the cards they are out of:
    /// as many when it is known which they are (Knights), more when it is not (Ruins).
    pub(crate) fn face_down(&self, k: Slot) -> (u8, Counts) {
        let column = self.supply.columns.as_slice().iter().find(|c| c.holds(k));
        column.map_or((0, Counts::default()), |c| (c.hidden, self.supply.face_down(c)))
    }

    /// The cards known to be in the Supply by kind. Less than `counts(Loc::Supply)` only of the kinds
    /// of a shuffled pile that does not hold every card its hidden ones can be.
    pub(crate) fn surely_in_supply(&self) -> Counts {
        let mut sure = self.supply.counts;
        for c in self.supply.columns.as_slice() {
            let shown = |k: Slot| c.cards.as_slice().iter().filter(|&&s| s == k).count() as u8;
            let kinds = || (c.first.index()..=c.last.index()).filter_map(Slot::new);
            if kinds().map(|k| usize::from(self.supply.counts.get(k))).sum::<usize>() > c.len() {
                kinds().for_each(|k| sure = sure.with(k, shown(k)));
            }
        }
        sure
    }

    /// The cards both players know of each pile of several kinds, from the bottom up, in the order of
    /// the piles.
    pub(crate) fn columns(&self) -> impl Iterator<Item = &[Slot]> {
        self.supply.columns.as_slice().iter().map(|c| c.cards.as_slice())
    }

    /// The cards both players know of the pile of several kinds that `k` belongs to, from the bottom
    /// up: the last is on top. Those under the first lie face down (`face_down`).
    pub(crate) fn column(&self, k: Slot) -> Option<&[Slot]> {
        self.supply.columns.as_slice().iter().find(|c| c.holds(k)).map(|c| c.cards.as_slice())
    }

    /// Test setup, not a game move: the uppermost `k` of its column comes to the top, so that it
    /// can be taken. The other cards keep their order. One that lies face down trades places with the
    /// lowest known card.
    #[cfg(any(test, kani))]
    pub(crate) fn bring_up(&mut self, k: Slot) {
        let left = self.supply.counts.get(k) > 0;
        if let Some(column) = self.supply.column_of(k).filter(|_| left) {
            let known = column.cards.as_slice().iter().rposition(|&c| c == k);
            if let Some(i) = known.or(Some(0).filter(|_| column.hidden > 0)) {
                column.cards.as_mut_slice()[i] = k;
                column.cards.as_mut_slice()[i..].rotate_left(1);
            }
        }
    }

    /// Test setup: the kind `k` is left with no pile, as a card that never had one (Necropolis).
    #[cfg(test)]
    pub(crate) fn remove_pile(&mut self, k: Slot) {
        let mut kept = Inline::default();
        for &p in self.supply.piles.as_slice().iter().filter(|p| !matches!(p.order, PileOrder::Uniform(u) if u == k)) {
            kept.push(p);
        }
        self.supply.piles = kept;
    }

    /// Whether some pile, of the Supply or beside it, is where a card of kind `k` goes back to.
    pub(crate) fn has_pile(&self, k: Slot) -> bool {
        self.supply.piles.as_slice().iter().any(|p| self.supply.holds(p, k))
    }

    /// Whether kind `k` is the one a pile of the Supply offers now: the kind of a pile of one kind,
    /// empty or not, or the card on top of a pile of several. Only those can be bought, gained or
    /// named (Dominion2nd p.5, Dominion-Empires-Rules p.5).
    pub(crate) fn in_supply(&self, k: Slot) -> bool {
        self.supply.piles.as_slice().iter().any(|p| p.in_supply && self.supply.offers(p, k))
    }

    /// Supply piles with no card left, each pile once however many kinds it holds.
    pub(crate) fn empty_supply_piles(&self) -> u8 {
        self.supply.piles.as_slice().iter().filter(|p| p.in_supply && self.supply.emptied(p)).count() as u8
    }

    /// Whether kind `k` comes from a Supply pile with no card left.
    pub(crate) fn from_empty_supply_pile(&self, k: Slot) -> bool {
        let mut piles = self.supply.piles.as_slice().iter().filter(|p| p.in_supply);
        piles.find(|p| self.supply.holds(p, k)).is_some_and(|p| self.supply.emptied(p))
    }

    /// Every card `p` has: hand, deck, discard pile, in play, the mats, the open set-aside group,
    /// the cards that wait set aside, a possessed turn's set-aside trash, and the kept-aside
    /// records `p` owns. For scoring at game end (Dominion2nd p.6) and Gardens.
    pub(crate) fn owned(&self, p: Player) -> Counts {
        let o = &self.own[p.index()];
        let mut c = o.hand;
        for z in [&o.deck.contents(), &o.discard, &o.tavern, &o.aside, &o.possessed_trash, &self.in_play(p)] {
            c.add_all(z);
        }
        c.add_all(&o.island);
        c.add_all(&o.village);
        c.add_all(&o.stranded);
        for (card, _) in self.waiting.as_slice().iter().filter(|w| w.group.owner() == p).filter_map(|w| w.card.card()) {
            c.add(card);
        }
        for a in self.kept_aside.as_slice().iter().filter(|a| a.owner == Some(p)) {
            c.add(a.card);
        }
        c
    }

    /// Live in-play records, and those of them that cannot settle into counts now (`pinned`).
    /// For the self-check's measurements.
    pub(in crate::kernel) fn records(&self, pending_hosts: HostSet) -> (usize, usize) {
        (self.play.live.len(), self.pinned(pending_hosts).and(self.play.live).len())
    }

    /// The first broken zone invariant, for the self-check: marks never exceed the cards they
    /// mark, the deck's unknown positions match its pool, positions past its length are reset,
    /// the length is within the cap, the discard pile has a top exactly when it holds cards and
    /// the top is one of them, and `by` and `kept` name only live records.
    pub(in crate::kernel) fn violation(&self) -> Option<String> {
        for (p, o) in self.own.iter().enumerate() {
            if let Some((k, _)) = o.hand_seen.iter().find(|&(k, n)| n > o.hand.get(k)) {
                return Some(format!("P{p} hand marks {k:?} past the hand"));
            }
            if let Some((k, _)) = o.discard_seen.iter().find(|&(k, n)| n > o.discard.get(k)) {
                return Some(format!("P{p} discard marks {k:?} past the pile"));
            }
            if let Some((k, _)) = o.village_seen.iter().find(|&(k, n)| n > o.village.get(k)) {
                return Some(format!("P{p} Native Village marks {k:?} past the mat"));
            }
            if let Some((k, _)) = o.stranded_seen.iter().find(|&(k, n)| n > o.stranded.get(k)) {
                return Some(format!("P{p} marks {k:?} past the cards nothing brings back"));
            }
            let unknown = o.deck.cells().iter().filter(|c| c.card().is_none()).count();
            if unknown != o.deck.pool.total() as usize {
                return Some(format!("P{p} deck: {unknown} unknown positions, pool of {}", o.deck.pool.total()));
            }
            if o.deck.len() > DECK_CAP || o.deck.cells[o.deck.len()..].iter().any(|&c| c != Cell::UNKNOWN) {
                return Some(format!("P{p} deck positions past its length are not reset"));
            }
            if o.discard_top.is_some() != (o.discard.total() > 0)
                || o.discard_top.is_some_and(|t| o.discard.get(t) == 0)
            {
                return Some(format!("P{p} discard top {:?} with {} cards", o.discard_top, o.discard.total()));
            }
        }
        for column in self.supply.columns.as_slice() {
            let lie = |k: Slot| column.cards.as_slice().iter().filter(|&&c| c == k).count();
            let kinds = (column.first.index()..=column.last.index()).filter_map(Slot::new);
            let counted: usize = kinds.map(|k| usize::from(self.supply.counts.get(k))).sum();
            let past = |&k: &Slot| !column.holds(k) || lie(k) > usize::from(self.supply.counts.get(k));
            if column.cards.as_slice().iter().any(past) || column.len() > counted {
                return Some(format!("the pile {:?} does not hold the cards the Supply counts", column.cards));
            }
        }
        let waiting = self.waiting.as_slice();
        let bad = |w: &Waiting| w.card.card().is_none_or(|(_, seen)| !seen.by(w.group.owner()));
        if waiting.windows(2).any(|w| w[0] > w[1]) || waiting.iter().any(bad) {
            return Some(
                "the cards that wait set aside are out of order, or their owner does not know one".to_string(),
            );
        }
        let gone = |i: u16| i != NO && !self.play.live.contains(i as usize);
        if self.play.live.iter().any(|ix| gone(self.play.cards[ix].by) || gone(self.play.cards[ix].kept)) {
            return Some("a record keeps a record that left play".to_string());
        }
        if self.play.busy.minus(self.play.live).len() != 0 {
            return Some("a record that left play is busy".to_string());
        }
        None
    }

    /// Test only: how many live records replay another (`kept` set), and how many a keeper
    /// holds (`by` set).
    #[cfg(test)]
    pub(in crate::kernel) fn keeping(&self) -> (usize, usize) {
        let live = || self.play.live.iter().map(|ix| &self.play.cards[ix]);
        (live().filter(|c| c.kept != NO).count(), live().filter(|c| c.by != NO).count())
    }

    /// Test only: names a top card for `p`'s discard pile without moving one, which no verb
    /// can do, so that the self-check's test sees `violation` reported.
    #[cfg(test)]
    pub(in crate::kernel) fn break_discard_top(&mut self, p: Player, top: Slot) {
        self.own[p.index()].discard_top = Some(top);
    }

    /// Test only: moves `card` from the Supply into a kept-aside record with no owner, which no
    /// verb writes (`Move::Inherit` names one), so that the self-check's test sees a card that
    /// only the census counts.
    #[cfg(test)]
    pub(in crate::kernel) fn keep_aside_unowned(&mut self, card: Slot) {
        assert!(self.supply.take(card), "a card of the Supply");
        self.kept_aside.push(Aside { card, owner: None, seen: Seen::BOTH });
    }

    /// Test only: what `viewer` knows of zone `at`, by kind. The other player's hand and discard
    /// pile are their seen marks; a deck is its positions `viewer` has seen; every other zone is
    /// public. For the card tests of who learns what.
    #[cfg(test)]
    pub(in crate::kernel) fn seen_by(&self, viewer: Player, at: Loc) -> Counts {
        let mut c = Counts::default();
        match at {
            Loc::Hand(p) if p != viewer => c = self.own[p.index()].hand_seen,
            Loc::Discard(p) if p != viewer => c = self.own[p.index()].discard_seen,
            Loc::VillageMat(p) if p != viewer => c = self.own[p.index()].village_seen,
            Loc::Stranded(p) if p != viewer => c = self.own[p.index()].stranded_seen,
            Loc::Waiting(g) => {
                for (card, _) in self.waiting_in(g).filter(|(_, s)| s.by(viewer)) {
                    c.add(card);
                }
            }
            Loc::Deck(p) => {
                for cell in self.own[p.index()].deck.cells() {
                    if let Some((card, _)) = cell.card().filter(|(_, s)| s.by(viewer)) {
                        c.add(card);
                    }
                }
            }
            _ => {
                for s in Slot::all() {
                    c.0[s.index()] = self.count(at, s);
                }
            }
        }
        c
    }

    /// Test only: the public top of `p`'s discard pile.
    #[cfg(test)]
    pub(in crate::kernel) fn discard_top(&self, p: Player) -> Option<Slot> {
        self.own[p.index()].discard_top
    }
}

impl Zones {
    fn has_room(&self, to: Loc) -> bool {
        match to {
            Loc::Deck(p) | Loc::DeckTop(p, _) => self.own[p.index()].deck.len() < DECK_CAP,
            Loc::Waiting(_) => !self.waiting.is_full(),
            _ => true,
        }
    }

    /// Takes one `card` out of `from`. `l` learn which card left; the result is everybody who
    /// knows it, including a player who had seen that deck position, and everybody when it was the
    /// top of a discard pile, which `uncover` then gives a new one. `None`, and no change, when
    /// the card is not there.
    fn take(&mut self, from: Loc, card: Slot, l: Seen) -> Option<Seen> {
        match from {
            Loc::Hand(p) => {
                let o = &mut self.own[p.index()];
                if !o.hand.remove(card) {
                    return None;
                }
                if l.by(p.other()) {
                    o.hand_seen.forget(card);
                } else {
                    o.hand_seen.forget_one_of_each();
                }
                Some(l)
            }
            Loc::Deck(p) => {
                let deck = &mut self.own[p.index()].deck;
                let ix = deck.at(0)?;
                let (_, seen) = deck.cells[ix].card().filter(|&(k, _)| k == card)?;
                deck.remove(ix);
                Some(seen.and(l))
            }
            Loc::DeckTop(p, n) => {
                let deck = &mut self.own[p.index()].deck;
                let ix = deck.find_seen(p, card, 0, n as usize)?;
                let base = deck.len().saturating_sub(n as usize);
                let marked = deck.cells[ix].card().is_some_and(|(_, seen)| seen.by(p.other()));
                deck.remove(ix);
                let len = deck.len();
                let stay = &mut deck.cells[base..len];
                if l.by(p.other()) {
                    // The cards looked at are in the owner's hand: the other player sees which card
                    // left and not from where. So a marked one of its kind is known no longer, and
                    // the others lie in an order that does not say which place is empty.
                    let alike = stay.iter_mut().find(|c| **c == Cell::known(card, Seen::BOTH));
                    if let Some(c) = alike.filter(|_| !marked) {
                        *c = c.without(p.other());
                    }
                    stay.sort_unstable();
                } else {
                    for c in stay {
                        *c = c.without(p.other());
                    }
                }
                Some(l)
            }
            Loc::Discard(p) | Loc::DiscardTop(p) => {
                let o = &mut self.own[p.index()];
                if !o.discard.remove(card) {
                    return None;
                }
                let gone = o.lost_top(card, matches!(from, Loc::DiscardTop(_)));
                let l = if gone { Seen::BOTH } else { l };
                if l.by(p.other()) {
                    o.discard_seen.forget(card);
                } else {
                    o.discard_seen.forget_one_of_each();
                }
                Some(l)
            }
            Loc::InPlay(p) => {
                if !self.play.settled[p.index()].remove(card) {
                    let ix = self
                        .play
                        .live
                        .iter()
                        .find(|&ix| self.play.cards[ix].owner == p && self.play.cards[ix].card == card)?;
                    self.release(ix);
                }
                Some(Seen::BOTH)
            }
            Loc::Tavern(p) => self.own[p.index()].tavern.remove(card).then_some(Seen::BOTH),
            Loc::IslandMat(p) => self.own[p.index()].island.remove(card).then_some(Seen::BOTH),
            Loc::VillageMat(p) | Loc::Stranded(p) => {
                let (mat, seen) = self.own[p.index()].face_down(from);
                if !mat.remove(card) {
                    return None;
                }
                if l.by(p.other()) {
                    seen.forget(card);
                } else {
                    seen.forget_one_of_each();
                }
                Some(l)
            }
            Loc::Waiting(g) => {
                let held = |w: &Waiting| w.group == g && w.card.card().is_some_and(|(k, _)| k == card);
                let i = self.waiting.as_slice().iter().position(held)?;
                let (_, seen) = self.waiting.remove(i).card.card()?;
                Some(seen.and(l))
            }
            Loc::Aside(p) => self.own[p.index()].aside.remove(card).then_some(Seen::BOTH),
            Loc::PossessedTrash(p) => self.own[p.index()].possessed_trash.remove(card).then_some(Seen::BOTH),
            Loc::Supply => self.supply.take(card).then_some(Seen::BOTH),
            Loc::Trash => self.trash.remove(card).then_some(Seen::BOTH),
        }
    }

    /// After every card of a move has left `from`: a discard pile shows its top, a new one drawn by
    /// `Chance` from the cards left when the old one went, and so does a shuffled pile.
    fn uncover(&mut self, from: Loc, pick: &mut Picker<'_>) {
        if from == Loc::Supply {
            self.supply.turn_up(pick);
        }
        if let Loc::Discard(p) | Loc::DiscardTop(p) = from {
            let o = &mut self.own[p.index()];
            if let Some(t) = o.discard_top.or_else(|| pick.top(p, &o.discard)) {
                o.show_top(t);
            }
        }
    }

    /// Puts `card` into `to`, known to `knows`. A deck must have room (`has_room`).
    fn put(&mut self, to: Loc, card: Slot, knows: Seen) {
        match to {
            Loc::Hand(p) => {
                let o = &mut self.own[p.index()];
                o.hand.add(card);
                if knows.by(p.other()) {
                    o.hand_seen.add(card);
                }
            }
            Loc::Deck(p) | Loc::DeckTop(p, _) => {
                // Room was checked before the card left its source.
                let _ = self.own[p.index()].deck.push(Cell::known(card, knows));
            }
            Loc::Discard(p) | Loc::DiscardTop(p) => {
                let o = &mut self.own[p.index()];
                o.discard.add(card);
                // Only a card the other player sees arrive becomes the top; a several-at-once
                // discard shows its own top afterwards.
                if knows.by(p.other()) {
                    o.discard_seen.add(card);
                    o.discard_top = Some(card);
                }
            }
            Loc::InPlay(p) => self.play.settled[p.index()].add(card),
            Loc::Tavern(p) => self.own[p.index()].tavern.add(card),
            Loc::IslandMat(p) => self.own[p.index()].island.add(card),
            Loc::VillageMat(p) | Loc::Stranded(p) => {
                let (mat, seen) = self.own[p.index()].face_down(to);
                mat.add(card);
                if knows.by(p.other()) {
                    seen.add(card);
                }
            }
            Loc::Waiting(group) => {
                self.waiting.push(Waiting { group, card: Cell::known(card, knows) });
                self.waiting.as_mut_slice().sort_unstable();
            }
            Loc::Aside(p) => self.own[p.index()].aside.add(card),
            Loc::PossessedTrash(p) => self.own[p.index()].possessed_trash.add(card),
            Loc::Supply => self.supply.put(card),
            Loc::Trash => self.trash.add(card),
        }
    }

    fn mv(&mut self, from: Loc, card: Slot, to: Loc, l: Seen, pick: &mut Picker<'_>) -> Done {
        if !self.has_room(to) {
            return NONE;
        }
        let Some(knows) = self.take(from, card, l) else { return NONE };
        self.uncover(from, pick);
        self.put(to, card, knows);
        did(1, Some(card))
    }

    /// `*self = *from`, writing of the waiting cards only the items live in one of the two.
    pub(in crate::kernel) fn copy_live(&mut self, from: &Zones) {
        let Zones { own, supply, trash, play, kept_aside, waiting } = from;
        self.own = *own;
        let Supply { counts, piles, columns } = supply;
        self.supply.counts = *counts;
        self.supply.piles = *piles;
        self.supply.columns.copy_live(columns);
        self.trash = *trash;
        self.play = *play;
        self.kept_aside = *kept_aside;
        self.waiting.copy_live(waiting);
    }

    /// The lowest number, from 1, of a group of `p` that holds no card. A play's effect waits
    /// only while its group holds one, so no pending effect names a number this returns.
    pub(in crate::kernel) fn free_group(&self, p: Player) -> Group {
        let held = |g| self.waiting.as_slice().iter().any(|w| w.group == g);
        let free = (1..=i8::MAX as u8).map(|n| Group::numbered(p, n)).find(|&g| !held(g));
        free.expect("WAITING_CAP is below the number of groups")
    }

    /// Every card of group `g` to `to`, a place of its owner's.
    fn empty_group(&mut self, g: Group, to: Loc, l: Seen, pick: &mut Picker<'_>) -> Done {
        let mut done = 0;
        loop {
            let Some(card) = self.waiting_in(g).next().map(|(card, _)| card) else { break };
            if self.mv(Loc::Waiting(g), card, to, l, pick).moved == 0 {
                break;
            }
            done += 1;
        }
        did(done, None)
    }

    /// The deck position `i` from the top, fixed if unknown, to `to`. For a card that nobody is
    /// looking at: its position is public, so whoever had seen it knows the card that left. A card
    /// looked at leaves by its kind from `Loc::DeckTop`, whose places are not public (`take`).
    fn from_deck(&mut self, p: Player, i: usize, to: Loc, l: Seen, pick: &mut Picker<'_>) -> Done {
        let deck = &mut self.own[p.index()].deck;
        let Some(ix) = deck.at(i) else { return NONE };
        let Some((card, knows)) = deck.fix(ix, l, pick, p) else { return NONE };
        deck.remove(ix);
        self.put(to, card, knows);
        did(1, Some(card))
    }

    /// The place from the top of the uppermost `card` among the top `n` cards of `p`'s deck, when both
    /// players have seen every one of them. Then its place is public too, and those left keep theirs.
    /// `None` when one of the `n` is hidden from a player: the empty place would tell of it (`take` from
    /// `Loc::DeckTop` is for those).
    fn shown_at(&self, p: Player, card: Slot, n: u8) -> Option<usize> {
        let top = self.own[p.index()].deck.cells().iter().rev().take(n.into());
        let kinds: Option<Vec<Slot>> =
            top.map(|c| c.card().filter(|&(_, seen)| seen == Seen::BOTH).map(|(k, _)| k)).collect();
        kinds?.iter().position(|&k| k == card)
    }

    /// Fixes the top `n` positions for `l`. The outcome's card is the top one.
    fn look(&mut self, p: Player, n: u8, l: Seen, pick: &mut Picker<'_>) -> Done {
        let deck = &mut self.own[p.index()].deck;
        let mut top = None;
        let mut done = 0;
        for i in 0..n as usize {
            let Some(ix) = deck.at(i) else { break };
            let Some((card, _)) = deck.fix(ix, l, pick, p) else { break };
            top = top.or(Some(card));
            done += 1;
        }
        did(done, top)
    }

    fn place_known(&mut self, p: Player, card: Slot, at: usize, end: usize, l: Seen) -> Done {
        let deck = &mut self.own[p.index()].deck;
        let end = end.min(deck.len());
        let Some(to) = deck.at(at) else { return NONE };
        let Some(from) = deck.find_seen(p, card, at, end) else { return NONE };
        deck.cells[from..=to].rotate_left(1);
        if !l.by(p.other()) && end > at + 1 {
            for c in &mut deck.cells[deck.len as usize - end..=to] {
                *c = c.without(p.other());
            }
        }
        did(1, Some(card))
    }

    /// The owner's selected cards in `from` to `to` at once. A discard shows one of them on top,
    /// drawn by `Chance`, and moves the rest for `l`; a trash shows them all (`l` is both).
    fn many(&mut self, p: Player, from: Loc, to: Loc, l: Seen, pick: &mut Picker<'_>) -> Done {
        if matches!(from, Loc::Deck(_)) {
            return NONE;
        }
        let selected = core::mem::take(&mut self.own[p.index()].selected);
        let mut rest = Counts::default();
        for (card, n) in selected.iter() {
            rest = rest.with(card, n.min(self.count(from, card)));
        }
        let top = if matches!(to, Loc::Discard(_)) { pick.top(p, &rest) } else { None };
        let (mut done, mut last) = (0u16, None);
        if let Some(t) = top {
            rest.remove(t);
            if self.take_one(from, done, t, Seen::BOTH, to) {
                done += 1;
            }
        }
        for (card, n) in rest.iter() {
            for _ in 0..n {
                if self.take_one(from, done, card, l, to) {
                    done += 1;
                    last = Some(card);
                }
            }
        }
        self.uncover(from, pick);
        if let Some(t) = top.filter(|_| done > 0) {
            self.own[p.index()].show_top(t);
            last = Some(t);
        }
        did(done, last)
    }

    /// One card of a bulk move, the `done`-th: a window of deck positions shrinks by the cards
    /// already taken from it, so that its lowest position stays put.
    fn take_one(&mut self, from: Loc, done: u16, card: Slot, l: Seen, to: Loc) -> bool {
        let from = match from {
            Loc::DeckTop(q, n) => Loc::DeckTop(q, n.saturating_sub(u8::try_from(done).unwrap_or(u8::MAX))),
            other => other,
        };
        if !self.has_room(to) {
            return false;
        }
        let Some(knows) = self.take(from, card, l) else { return false };
        self.put(to, card, knows);
        true
    }

    fn discard_to_deck_shown(&mut self, p: Player, card: Slot, n: u8, pick: &mut Picker<'_>) -> Done {
        let o = &mut self.own[p.index()];
        let mut done = 0;
        while done < n && o.deck.len() < DECK_CAP && o.discard.remove(card) {
            o.discard_seen.forget(card);
            let _ = o.deck.push(Cell::known(card, Seen::BOTH));
            done += 1;
        }
        if done == 0 {
            return NONE;
        }
        o.lost_top(card, false);
        self.uncover(Loc::Discard(p), pick);
        did(done.into(), Some(card))
    }

    fn discard_aside(&mut self, p: Player, mask: u64, pick: &mut Picker<'_>) -> Done {
        let o = &mut self.own[p.index()];
        let mut moving = Counts::default();
        for (card, n) in o.aside.iter().filter(|&(s, _)| mask >> s.index() & 1 != 0) {
            moving = moving.with(card, n);
        }
        for (card, n) in moving.iter() {
            o.aside = o.aside.with(card, o.aside.get(card) - n);
        }
        self.discard_shown(p, &moving, pick)
    }

    fn discard_from_top(&mut self, p: Player, positions: u8, l: Seen, pick: &mut Picker<'_>) -> Done {
        let deck = &mut self.own[p.index()].deck;
        let mut moving = Counts::default();
        for i in (0..u8::BITS as usize).rev().filter(|i| positions >> i & 1 != 0) {
            let Some(ix) = deck.at(i) else { continue };
            let Some((card, _)) = deck.fix(ix, l, pick, p) else { continue };
            deck.remove(ix);
            moving.add(card);
        }
        self.discard_shown(p, &moving, pick)
    }

    /// Cards both players see, taken from where they lay, arrive in the discard pile at once.
    fn discard_shown(&mut self, p: Player, moving: &Counts, pick: &mut Picker<'_>) -> Done {
        let Some(top) = pick.top(p, moving) else { return NONE };
        let o = &mut self.own[p.index()];
        o.discard.add_all(moving);
        o.discard_seen.add_all(moving);
        o.show_top(top);
        did(moving.total(), Some(top))
    }

    fn shuffle_aside_into_deck(&mut self, p: Player) -> Done {
        let o = &mut self.own[p.index()];
        let n = o.aside.total() as usize;
        let len = o.deck.len();
        if n == 0 && o.deck.cells().iter().all(|c| c.card().is_none()) || len + n > DECK_CAP {
            return NONE;
        }
        let mut pool = o.deck.contents();
        pool.add_all(&o.aside);
        o.aside = Counts::default();
        o.deck = Deck { pool, len: (len + n) as u16, ..Deck::EMPTY };
        did(n as u16, None)
    }

    /// To a player who is not among `l` each card goes unseen, and of every kind that player still knows
    /// what must have stayed (`Counts::forget_one_of_each`).
    fn shuffle_into_deck(&mut self, p: Player, from: Loc, l: Seen, pick: &mut Picker<'_>) -> Done {
        if from != Loc::Hand(p) && from != Loc::Discard(p) {
            return NONE;
        }
        let stay = core::mem::take(&mut self.own[p.index()].selected);
        let mut going = Counts::default();
        for (card, n) in self.counts(from).iter() {
            going = going.with(card, n.saturating_sub(stay.get(card)));
        }
        let (deck, n) = (&self.own[p.index()].deck, going.total());
        let known = deck.cells().iter().any(|c| c.card().is_some());
        if n == 0 && !known || deck.len() + usize::from(n) > DECK_CAP {
            return NONE;
        }
        let (mut pool, len) = (deck.contents(), deck.len + n);
        pool.add_all(&going);
        for (card, n) in going.iter() {
            for _ in 0..n {
                self.take(from, card, l);
            }
        }
        self.own[p.index()].deck = Deck { pool, len, ..Deck::EMPTY };
        self.uncover(from, pick);
        did(n, None)
    }

    fn piles_to_hand(&mut self, p: Player, l: Seen) -> Done {
        let o = &mut self.own[p.index()];
        let (deck, discard) = (core::mem::replace(&mut o.deck, Deck::EMPTY), core::mem::take(&mut o.discard));
        let mut seen = core::mem::take(&mut o.discard_seen);
        for cell in deck.cells() {
            if let Some((card, _)) = cell.card().filter(|(_, s)| s.by(p.other())) {
                seen.add(card);
            }
        }
        let mut came = deck.contents();
        came.add_all(&discard);
        o.discard_top = None;
        o.hand.add_all(&came);
        o.hand_seen.add_all(if l.by(p.other()) { &came } else { &seen });
        did(came.total(), None)
    }

    fn deck_to_discard(&mut self, p: Player, pick: &mut Picker<'_>) -> Done {
        let o = &mut self.own[p.index()];
        let moving = o.deck.contents();
        let Some(top) = pick.top(p, &moving) else { return NONE };
        for cell in o.deck.cells() {
            if let Some((card, _)) = cell.card().filter(|(_, s)| s.by(p.other())) {
                o.discard_seen.add(card);
            }
        }
        o.deck = Deck::EMPTY;
        o.discard.add_all(&moving);
        o.show_top(top);
        did(moving.total(), Some(top))
    }

    /// Fixes every position left (seen by nobody), then puts the discard pile beneath them as
    /// unknown positions. The discard pile's seen marks and top go with it.
    fn shuffle(&mut self, p: Player, pick: &mut Picker<'_>) -> Done {
        let o = &mut self.own[p.index()];
        let n = o.discard.total() as usize;
        let len = o.deck.len();
        if n == 0 || len + n > DECK_CAP {
            return NONE;
        }
        for ix in 0..len {
            if o.deck.fix(ix, Seen::NOBODY, pick, p).is_none() {
                return NONE;
            }
        }
        o.deck.cells.copy_within(0..len, n);
        o.deck.cells[..n].fill(Cell::UNKNOWN);
        o.deck.len = (len + n) as u16;
        o.deck.pool = o.discard;
        o.discard = Counts::default();
        o.discard_seen = Counts::default();
        o.discard_top = None;
        did(n as u16, None)
    }

    /// `p`'s records that Clean-up takes out of play.
    fn leaving(&self, p: Player, hosts: HostSet) -> HostSet {
        self.play.live.minus(self.staying(hosts)).iter().filter(|&ix| self.play.cards[ix].owner == p).collect()
    }

    /// The cards of kind `card` that do not stay go back to their pile: all of them, or of a pile
    /// of several kinds the first played alone, as a card of another kind may come between two. A
    /// settled card hosts nothing, so it leaves play as a record that does not stay does.
    fn return_from_play(&mut self, p: Player, hosts: HostSet, card: Slot) -> Done {
        if self.play.keeps_order(card) {
            let leaving = self.leaving(p, hosts);
            let mut order = self.play.order.as_slice().iter().map(|&ix| usize::from(ix));
            let Some(ix) = order.find(|&ix| leaving.contains(ix) && self.play.cards[ix].card == card) else {
                return NONE;
            };
            self.release(ix);
            self.supply.put(card);
            return did(1, Some(card));
        }
        let settled = &mut self.play.settled[p.index()];
        let mut n = settled.get(card);
        *settled = settled.with(card, 0);
        for ix in
            self.leaving(p, hosts).iter().filter(|&ix| self.play.cards[ix].card == card).collect::<HostSet>().iter()
        {
            self.release(ix);
            n += 1;
        }
        for _ in 0..n {
            self.supply.put(card);
        }
        did(n as u16, (n > 0).then_some(card))
    }

    fn cleanup(&mut self, p: Player, hosts: HostSet, l: Seen, pick: &mut Picker<'_>) -> Done {
        let leaving = self.leaving(p, hosts);
        let mut played = self.play.settled[p.index()];
        for ix in leaving.iter() {
            played.add(self.play.cards[ix].card);
        }
        let kept = core::mem::take(&mut self.own[p.index()].selected);
        let mut hand = self.own[p.index()].hand;
        for (card, n) in kept.iter() {
            // A selection holds cards of the hand; of one that does not, nothing is kept.
            (0..n).for_each(|_| _ = hand.remove(card));
        }
        let o = &mut self.own[p.index()];
        if l.by(p.other()) {
            // The possessor saw the hand they chose from, so they know what stays in it too.
            o.hand_seen = o.hand;
        }
        let mut moving = hand;
        moving.add_all(&played);
        let Some(top) = pick.top(p, &moving) else { return NONE };
        for ix in leaving.iter() {
            self.release(ix);
        }
        self.play.settled[p.index()] = Counts::default();
        if kept.total() > 0 {
            let o = &mut self.own[p.index()];
            o.discard.add_all(&played);
            o.discard_seen.add_all(&played);
            for (card, n) in hand.iter() {
                for i in 0..n {
                    let shown = card == top && i == 0 && played.get(top) == 0;
                    self.take_one(Loc::Hand(p), 0, card, if shown { Seen::BOTH } else { l }, Loc::Discard(p));
                }
            }
            self.own[p.index()].show_top(top);
            return did(moving.total(), Some(top));
        }
        let o = &mut self.own[p.index()];
        let known = o.hand_seen;
        o.hand = Counts::default();
        o.hand_seen = Counts::default();
        o.discard.add_all(&moving);
        o.discard_seen.add_all(&played);
        o.discard_seen.add_all(&known);
        o.show_top(top);
        did(moving.total(), Some(top))
    }

    /// What `p` has in play by kind: settled counts and live records.
    pub(crate) fn in_play(&self, p: Player) -> Counts {
        let mut c = self.play.settled[p.index()];
        for r in self.play.live.iter().map(|ix| &self.play.cards[ix]).filter(|r| r.owner == p) {
            c.add(r.card);
        }
        c
    }

    /// Known positions `p` has seen among the top `n`, by kind.
    fn deck_top(&self, p: Player, n: u8) -> Counts {
        let deck = &self.own[p.index()].deck;
        let mut c = Counts::default();
        for cell in &deck.cells()[deck.len().saturating_sub(n as usize)..] {
            if let Some((card, _)) = cell.card().filter(|(_, s)| s.by(p)) {
                c.add(card);
            }
        }
        c
    }

    /// Out of line, so that a count of any other zone stays a table read where it is asked for.
    #[inline(never)]
    fn count_waiting(&self, g: Group, card: Slot) -> usize {
        self.waiting_in(g).filter(|&(k, _)| k == card).count()
    }

    fn waiting_in(&self, g: Group) -> impl Iterator<Item = (Slot, Seen)> + '_ {
        self.waiting.as_slice().iter().filter(move |w| w.group == g).filter_map(|w| w.card.card())
    }

    /// The hidden-departure rule for a group: `viewer` does not see which of its cards leaves, so
    /// every kind `viewer` has seen in it loses one mark. The cards of a group are in order of who
    /// has seen them, then of kind, so the marked cards of one kind are neighbours, and `take`
    /// finds a card without the mark first.
    fn forget_waiting(&mut self, g: Group, viewer: Player) {
        let mut last = None;
        for w in self.waiting.as_mut_slice().iter_mut().filter(|w| w.group == g) {
            if let Some((card, _)) = w.card.card().filter(|&(k, seen)| seen.by(viewer) && last != Some(k)) {
                w.card = w.card.without(viewer);
                last = Some(card);
            }
        }
        self.waiting.as_mut_slice().sort_unstable();
    }

    fn unselected(&self, at: Loc, card: Slot) -> u8 {
        let selected = at.owner().map_or(0, |p| self.own[p.index()].selected.get(card));
        self.count(at, card).saturating_sub(selected)
    }

    /// How many records are in play.
    pub(in crate::kernel) fn live_records(&self) -> usize {
        self.play.live.len()
    }

    /// The rank of record `ix` among the records in play: how many of them have a lower index.
    pub(in crate::kernel) fn live_rank(&self, ix: usize) -> usize {
        self.play.live.rank(ix)
    }

    /// Whether record `ix` is in play.
    pub(in crate::kernel) fn is_live(&self, ix: usize) -> bool {
        ix < IN_PLAY_CAP && self.play.live.contains(ix)
    }

    /// The handle of the live record `ix`.
    pub(in crate::kernel) fn handle(&self, ix: usize) -> PlayRef {
        PlayRef { ix: ix as u8, gen: self.play.cards[ix].gen }
    }

    pub(in crate::kernel) fn live(&self, r: PlayRef) -> Option<usize> {
        let ix = r.ix();
        (ix < IN_PLAY_CAP && self.play.live.contains(ix) && self.play.cards[ix].gen == r.gen).then_some(ix)
    }

    /// The observation's form of the in-play records: a function of the records in play now and
    /// of the places that hold a handle to each (`places`, by index, from the frames and the
    /// pending effects in the order they hold them), and of nothing else. A free index holds
    /// `Played::EMPTY`, whose generation is 0, not what was there before (a count of earlier
    /// plays, which no player may see). The live records come first, generation 0, in an order
    /// read from what they are: its place in the order of play where that order is kept
    /// (`InPlay::order`), owner, card, whether busy, the places that hold them, and the records they point to and that point to them by `by` and `kept`,
    /// refined until no record is told apart from another any more (colour refinement). The
    /// index a play takes is the lowest free one, so it depends on which records were in play
    /// and left before; this order does not. Records left in a tie are told apart by nothing
    /// refinement reads, and the index order between them decides. `by` and `kept` follow the
    /// move, and the returned `Relabel` moves every handle held elsewhere. The engine's own state
    /// never takes this form: `State::observe` makes it on its copy.
    ///
    /// `refine`: refine even when no record has a link (`by` or `kept`), which changes nothing
    /// (the test `the_fast_and_the_slow_path_of_the_canonical_records_agree`).
    /// `places`, by the rank of each live record among them (`live_rank`), at least as many as
    /// are live, are read, and then hold what the returned `Relabel` reads.
    pub(in crate::kernel) fn canonical_records<'a>(&mut self, places: &'a mut [u64], refine: bool) -> Relabel<'a> {
        // The work arrays hold the live records only, at a size picked from their number (the
        // most measured in play at once is 71).
        match self.play.live.len() {
            0..=16 => self.canonical::<16>(places, refine),
            17..=64 => self.canonical::<64>(places, refine),
            _ => self.canonical::<IN_PLAY_CAP>(places, refine),
        }
    }

    /// `canonical_records` with work arrays of `N`, at least the number of live records. Record
    /// `k` of the work arrays is the `k`th live index, ascending, so that `k` orders as the index.
    fn canonical<'a, const N: usize>(&mut self, places: &'a mut [u64], refine: bool) -> Relabel<'a> {
        let p = &self.play;
        let (mut live, mut old, mut what, mut at) = ([0u16; N], [Played::EMPTY; N], [0u64; N], [0u64; N]);
        let (mut n, mut linked) = (0, false);
        for ix in p.live.iter() {
            let c = p.cards[ix];
            let (owner, card) = (c.owner.index() as u64, c.card.index() as u64);
            let place = p.order.as_slice().iter().position(|&r| usize::from(r) == ix).map_or(0, |i| i as u64 + 1);
            what[n] = place << 32 | owner << 24 | card << 16 | u64::from(p.busy.contains(ix));
            (live[n], old[n], at[n]) = (ix as u16, c, places[n]);
            linked |= c.by != NO || c.kept != NO;
            n += 1;
        }
        let (live, old) = (&live[..n], &old[..n]);
        // The order is by what a record is, then by the places that hold it, then by its colour
        // after refinement over `by` and `kept`. Without links refinement tells no records apart
        // that the first two do not, so the fast path leaves every colour 0 and skips it.
        let mut color = [0u64; N];
        if linked || refine {
            for ((c, &w), &a) in color.iter_mut().zip(&what).zip(&at).take(n) {
                *c = fold(w, a);
            }
            refine_colors::<N>(live, old, &mut color[..n]);
        }
        let mut order = [0u16; N];
        for (k, o) in order[..n].iter_mut().enumerate() {
            *o = k as u16;
        }
        let order = &mut order[..n];
        order.sort_unstable_by_key(|&k| (what[k as usize], at[k as usize], color[k as usize], k));
        let mut busy = HostSet::EMPTY;
        for (new, &k) in order.iter().enumerate() {
            let ix = live[k as usize] as usize;
            places[k as usize] = new as u64 | u64::from(old[k as usize].gen) << 16;
            if p.busy.contains(ix) {
                busy.insert(new);
            }
        }
        let moved = Relabel { live: p.live, to: places };
        let mut now_live = HostSet::EMPTY;
        self.play.cards[n..].fill(Played::EMPTY);
        for (new, &k) in order.iter().enumerate() {
            let c = old[k as usize];
            let to = |r: u16| moved.index(r).unwrap_or(NO);
            self.play.cards[new] = Played { gen: 0, by: to(c.by), kept: to(c.kept), ..c };
            now_live.insert(new);
        }
        self.play.live = now_live;
        self.play.busy = busy;
        for r in self.play.order.as_mut_slice() {
            *r = moved.index(u16::from(*r)).expect("a card leaves the order with its record") as u8;
        }
        moved
    }

    /// The record leaves play: its handles go stale and nothing keeps it any more.
    fn release(&mut self, ix: usize) {
        let gen = self.play.cards[ix].gen.wrapping_add(1);
        self.play.cards[ix] = Played { gen, ..Played::EMPTY };
        self.play.live.remove(ix);
        self.play.busy.remove(ix);
        if let Some(i) = self.play.order.as_slice().iter().position(|&r| usize::from(r) == ix) {
            self.play.order.remove(i);
        }
        for i in self.play.live.iter() {
            let c = &mut self.play.cards[i];
            if c.by == ix as u16 {
                c.by = NO;
            }
            if c.kept == ix as u16 {
                c.kept = NO;
            }
        }
    }

    /// The records that need their identity now: busy, a host of a pending effect, or a card that played a host or a busy card directly: what `staying`
    /// keeps at Clean-up, and `staying` over the busy records. A card whose card is still busy
    /// may yet stay with a host (that play can register a later effect). A card that played a
    /// card that is neither busy nor a host, or was played by one, needs no identity: only
    /// `staying` reads what `keep` records, and a repeat is part of the played card's own busy play.
    /// A record with a place in the order of play keeps it (`InPlay::order`).
    fn pinned(&self, pending_hosts: HostSet) -> HostSet {
        let placed = self.play.order.as_slice().iter().map(|&ix| usize::from(ix)).collect();
        self.staying(pending_hosts).union(self.staying(self.play.busy)).union(placed)
    }

    /// A live record that can lose its identity (not `pinned`), the lowest slot first.
    fn settleable(&self, pending_hosts: HostSet) -> Option<usize> {
        self.play.live.minus(self.pinned(pending_hosts)).first()
    }

    /// Of several copies of a selected card in play, one that nothing keeps there is taken first
    /// (Q-0351): settles that many of `p`'s records that would leave at Clean-up, and `take`
    /// takes a settled card before a record.
    fn settle_leaving(&mut self, p: Player, hosts: HostSet) {
        let leaving = self.leaving(p, hosts).minus(self.play.busy);
        let selected = self.own[p.index()].selected;
        for (card, n) in selected.iter() {
            let wanted = n.saturating_sub(self.play.settled[p.index()].get(card));
            let copies: HostSet = leaving.iter().filter(|&ix| self.play.cards[ix].card == card).collect();
            for ix in copies.iter().take(wanted as usize) {
                self.settle(ix);
            }
        }
    }

    /// The cards of `p` that Clean-up takes out of play, by kind.
    pub(in crate::kernel) fn leaving_cards(&self, p: Player, hosts: HostSet) -> Counts {
        let mut c = self.play.settled[p.index()];
        for ix in self.leaving(p, hosts).iter() {
            c.add(self.play.cards[ix].card);
        }
        c
    }

    /// Settles, unless one is, a card of kind `card` that nothing keeps in `p`'s play, so that it is the
    /// one `take` takes: of a pile whose order of play counts, the first played. `false` when there is
    /// none: every copy in play stays there.
    pub(in crate::kernel) fn free_one(&mut self, p: Player, hosts: HostSet, card: Slot) -> bool {
        if self.play.settled[p.index()].get(card) > 0 {
            return true;
        }
        let leaving = self.leaving(p, hosts);
        let free = |&ix: &usize| leaving.contains(ix) && self.play.cards[ix].card == card;
        let first_played = self.play.order.as_slice().iter().map(|&ix| usize::from(ix)).find(free);
        let Some(ix) = first_played.or_else(|| leaving.iter().find(free)) else { return false };
        self.settle(ix);
        true
    }

    /// The record's card stays in play as a count, without identity.
    fn settle(&mut self, ix: usize) {
        let c = self.play.cards[ix];
        if self.play.live.contains(ix) {
            self.play.settled[c.owner.index()].add(c.card);
            self.release(ix);
        }
    }
}

#[cfg(test)]
impl Zones {
    /// Test only: writes a different generation and stale fields into every free record, as a
    /// different history of plays and releases would have left them.
    pub(in crate::kernel) fn scribble_free_records(&mut self) {
        for ix in (0..IN_PLAY_CAP).filter(|&ix| !self.play.live.contains(ix)) {
            let c = &mut self.play.cards[ix];
            *c = Played { gen: c.gen.wrapping_add(ix as u8 | 1), owner: Player::P1, by: 0, kept: 1, ..*c };
        }
    }

    /// Test only: a live record points to another by `by` or `kept`.
    pub(in crate::kernel) fn has_links(&self) -> bool {
        self.play.live.iter().any(|ix| self.play.cards[ix].by != NO || self.play.cards[ix].kept != NO)
    }

    /// From now on every entry into play settles each record the rule allows (`InPlay::eager`).
    pub(in crate::kernel) fn settle_eagerly(&mut self) {
        self.play.eager = true;
    }

    /// Test setup for `verify_turns`, not a game move: the Supply count of `k` becomes `n`, so
    /// the cards its exploration hands out never run a pile out.
    pub(in crate::kernel) fn set_supply(&mut self, k: Slot, n: u8) {
        assert!(self.supply.column_of(k).is_none(), "a pile of several kinds keeps an order");
        self.supply.counts = self.supply.counts.with(k, n);
    }

    /// Test setup, not a game move: a `k` leaves the trash for the Supply's counts, from where
    /// the kit hands it out.
    pub(in crate::kernel) fn trash_to_supply(&mut self, k: Slot) {
        assert!(self.trash.remove(k), "no copy in the trash");
        self.supply.put(k);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chance::{DrawPick, FateDeck, Rng};
    use crate::ids::id;
    use std::collections::BTreeMap;

    const P0: Player = Player::P0;
    const P1: Player = Player::P1;

    fn s(i: usize) -> Slot {
        Slot::new(i).expect("a test slot below MAX_KINDS")
    }
    const COPPER: usize = 0;
    const SILVER: usize = 1;
    const GOLD: usize = 2;
    const ESTATE: usize = 3;
    const KINDS: usize = 24;

    /// 24 kinds with card files, in slot order.
    fn kinds() -> KindTable {
        KindTable::new(&[
            id::COPPER,
            id::SILVER,
            id::GOLD,
            id::ESTATE,
            id::DUCHY,
            id::PROVINCE,
            id::CURSE,
            id::POTION,
            id::VILLAGE,
            id::SMITHY,
            id::FESTIVAL,
            id::LABORATORY,
            id::MARKET,
            id::MILITIA,
            id::MOAT,
            id::THRONE_ROOM,
            id::CELLAR,
            id::CHAPEL,
            id::LIBRARY,
            id::BUREAUCRAT,
            id::BANDIT,
            id::MINE,
            id::REMODEL,
            id::ARTISAN,
        ])
        .expect("24 kinds with card files")
    }

    fn counts(of: &[(usize, u8)]) -> Counts {
        of.iter().fold(Counts::default(), |c, &(k, n)| c.with(s(k), n))
    }

    /// `n` cards spread evenly over the kinds 1 to 5 (a kind holds at most 255): the largest
    /// zone a test builds is `DECK_CAP`, 1,024 cards, 205 of a kind.
    fn spread(n: usize) -> Vec<(usize, u8)> {
        (1..=5).map(|k| (k, u8::try_from(n / 5 + usize::from(k <= n % 5)).expect("at most 255 of a kind"))).collect()
    }

    /// A two-player game: each deck 7 Copper and 3 Estate, unknown; the Supply holds the rest,
    /// 305 cards in all.
    fn start() -> Zones {
        let mut supply =
            counts(&[(COPPER, 46), (SILVER, 20), (GOLD, 15), (ESTATE, 8), (4, 8), (5, 8), (6, 10), (7, 10)]);
        for k in 8..KINDS {
            supply = supply.with(s(k), 10);
        }
        let deck = counts(&[(COPPER, 7), (ESTATE, 3)]);
        Zones::new(supply, [deck, deck]).expect("305 cards fit")
    }

    struct Fx {
        z: Zones,
        k: KindTable,
        rng: Rng,
    }

    impl Fx {
        fn new() -> Fx {
            Fx { z: start(), k: kinds(), rng: Rng::new(1) }
        }

        fn apply(&mut self, owner: Player, m: Move) -> Outcome {
            self.z.apply(&self.k, owner, owner, m, &mut self.rng)
        }

        fn possessed(&mut self, owner: Player, m: Move) -> Outcome {
            self.z.apply(&self.k, owner, owner.other(), m, &mut self.rng)
        }

        fn o(&self, p: Player) -> &Own {
            &self.z.own[p.index()]
        }

        fn om(&mut self, p: Player) -> &mut Own {
            &mut self.z.own[p.index()]
        }

        /// Sets `p`'s deck to these positions, bottom first, and an unknown pool beneath them.
        fn deck(&mut self, p: Player, pool: &[(usize, u8)], cells: &[(usize, Seen)]) {
            let pool = counts(pool);
            let mut d = Deck { pool, len: pool.total(), ..Deck::EMPTY };
            for &(k, seen) in cells {
                assert!(d.push(Cell::known(s(k), seen)));
            }
            self.om(p).deck = d;
        }

        fn cell(&self, p: Player, from_top: usize) -> Option<(Slot, Seen)> {
            let d = &self.o(p).deck;
            d.cells[d.at(from_top)?].card()
        }
    }

    fn owner_only() -> Seen {
        Seen::only(P0)
    }

    // --- Limits ---------------------------------------------------------------------------

    /// A2 (round 2): no known position equals `UNKNOWN`, for every slot a game can have and every
    /// set of players who saw it, and each decodes back to itself.
    #[test]
    fn deck_cell_never_reads_as_unknown() {
        for slot in Slot::all() {
            for seen in 0..4u8 {
                let cell = Cell::known(slot, Seen(seen));
                assert_ne!(cell, Cell::UNKNOWN, "slot {slot:?} seen {seen:#b}");
                assert_eq!(cell.card(), Some((slot, Seen(seen))));
            }
        }
        assert_eq!(Cell::UNKNOWN.card(), None);
    }

    /// A cell takes a `Slot`, and no `Slot` exists at or above the kind limit: the refusal is
    /// at `Slot::new`, so slot 63, whose pattern seen by both is `UNKNOWN`, cannot be encoded.
    #[test]
    fn a_cell_cannot_be_built_for_a_slot_at_or_above_the_kind_limit() {
        for i in 0..=usize::from(u8::MAX) + 1 {
            assert_eq!(Slot::new(i).is_some(), i < MAX_KINDS, "slot {i}");
        }
        assert_eq!(Slot::all().count(), MAX_KINDS);
        assert!(Slot::new(MAX_KINDS).is_none());
    }

    #[test]
    fn zones_new_refuses_more_cards_than_a_deck_holds_or_255_of_one_kind() {
        let deck = counts(&[(COPPER, 7), (ESTATE, 3)]);
        // 20 cards in the starting decks; the rest in the Supply, 255 of a kind at most.
        let supply = |n: usize| counts(&spread(n));
        assert!(Zones::new(supply(321 - 20), [deck, deck]).is_some(), "the old limit plus one card, 321");
        assert!(Zones::new(supply(DECK_CAP - 20), [deck, deck]).is_some(), "{DECK_CAP} cards");
        assert!(Zones::new(supply(DECK_CAP + 1 - 20), [deck, deck]).is_none(), "{} cards", DECK_CAP + 1);
        assert!(Zones::new(counts(&[(COPPER, 242)]), [deck, deck]).is_none(), "242 + 14 = 256 Coppers");
        assert!(Zones::new(counts(&[(COPPER, 241)]), [deck, deck]).is_some(), "241 + 14 = 255 Coppers");
    }

    /// The deck cap cannot be reached through moves (`Zones::new` and conservation); at the cap a
    /// move into the deck does nothing.
    #[test]
    fn a_full_deck_refuses_every_move_into_it() {
        let mut fx = Fx::new();
        fx.deck(P0, &spread(DECK_CAP), &[]);
        assert_eq!(fx.z.size(Loc::Deck(P0)) as usize, DECK_CAP);
        fx.om(P0).hand = counts(&[(SILVER, 1)]);
        fx.om(P0).discard = counts(&[(GOLD, 1)]);
        fx.om(P0).aside = counts(&[(ESTATE, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        let r = fx.z.enter_play(&fx.k, P0, s(SILVER), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record");
        let before = (fx.z, fx.rng);
        for m in [
            Move::Gain(s(SILVER), GainTo::DeckTop),
            Move::Topdeck(s(SILVER)),
            Move::RevealTopdeck(s(SILVER)),
            Move::DiscardToDeck(s(GOLD)),
            Move::DiscardToDeckShown(s(GOLD), 1),
            Move::Shuffle,
            Move::ShuffleAsideIntoDeck,
            Move::LeavePlay(r, Loc::Deck(P0)),
        ] {
            assert_eq!(fx.apply(P0, m), NOTHING, "{m:?}");
            assert_eq!((fx.z, fx.rng), before, "{m:?} changed nothing");
        }
    }

    /// The log's count of a move holds the whole number of cards, past the 255 that `Outcome`
    /// can say: a shuffle, a deck put into the discard pile and a revealed discard pile of 300
    /// cards each log `count` 300, and the owner sees 300 cards in the entry, while the engine's
    /// own outcome reads 255.
    #[test]
    fn the_log_counts_a_move_of_more_than_255_cards_whole() {
        use crate::view::{Entry, Journal, Watched};
        let pool = spread(300);
        for m in [Move::Shuffle, Move::DeckToDiscard, Move::RevealDiscard] {
            let mut fx = Fx::new();
            if m == Move::DeckToDiscard {
                fx.deck(P0, &pool, &[]);
            } else {
                fx.deck(P0, &[], &[]);
                fx.om(P0).discard = counts(&pool);
                fx.om(P0).discard_top = Some(s(1));
            }
            let mut w = Watched { inner: Rng::new(1), journal: Journal::default() };
            let o = fx.z.apply(&fx.k, P0, P0, m, &mut w);
            assert_eq!(o.moved, 255, "{m:?}: the outcome saturates");
            let log = w.journal.seen_by(P0);
            let [Entry::Moved { player, count, cards, .. }] = &log[..] else { panic!("{m:?}: one entry, {log:?}") };
            assert_eq!((*player, *count, cards.len()), (P0, 300, 300), "{m:?}");
        }
    }

    /// A deck at the full capacity, one pool of `DECK_CAP` cards: every card is drawn, the hand
    /// goes to the discard pile, a shuffle puts all of them back into a deck of `DECK_CAP`
    /// positions, one more draw leaves `DECK_CAP - 1`, and looking at the top fixes positions.
    /// Nothing is lost at any step (the census of each kind and the sizes stay), and the cells
    /// past `len` stay unknown.
    #[test]
    fn a_deck_at_the_full_capacity_draws_shuffles_and_looks_without_loss() {
        let mut fx = Fx::new();
        let pool = spread(DECK_CAP);
        fx.deck(P0, &pool, &[]);
        let census = |fx: &Fx, at: Loc| -> Vec<(usize, u8)> { (1..=5).map(|k| (k, fx.z.count(at, s(k)))).collect() };
        assert_eq!(census(&fx, Loc::Deck(P0)), pool);
        for i in 0..DECK_CAP {
            assert!(fx.apply(P0, Move::Draw).card.is_some(), "draw {i}");
        }
        assert_eq!((fx.z.size(Loc::Deck(P0)), fx.z.size(Loc::Hand(P0)) as usize), (0, DECK_CAP));
        assert_eq!(census(&fx, Loc::Hand(P0)), pool);
        fx.om(P0).discard = fx.o(P0).hand;
        fx.om(P0).hand = Counts::default();
        assert!(fx.apply(P0, Move::Shuffle).moved > 0, "the whole discard pile shuffled into the deck");
        assert_eq!(fx.z.size(Loc::Deck(P0)) as usize, DECK_CAP);
        assert!(fx.apply(P0, Move::Draw).card.is_some());
        assert_eq!((fx.z.size(Loc::Deck(P0)) as usize, fx.z.size(Loc::Hand(P0))), (DECK_CAP - 1, 1));
        assert_eq!(fx.apply(P0, Move::Look(4)).moved, 4);
        let known = (0..4).filter(|&i| fx.z.known_top(P0, i).is_some()).count();
        assert_eq!(known, 4, "the four looked at");
        let all: Vec<(usize, u8)> =
            (1..=5).map(|k| (k, fx.z.count(Loc::Deck(P0), s(k)) + fx.z.count(Loc::Hand(P0), s(k)))).collect();
        assert_eq!(all, pool, "the census of each kind");
        assert!(fx.o(P0).deck.cells[fx.o(P0).deck.len()..].iter().all(|&c| c == Cell::UNKNOWN));
    }

    fn fill_play(fx: &mut Fx, busy: bool) -> Vec<PlayRef> {
        let mut refs = Vec::new();
        for i in 0..IN_PLAY_CAP {
            fx.z.set_supply(s(i % KINDS), 1);
            let r =
                fx.z.enter_play(&fx.k, P0, s(i % KINDS), Loc::Supply, HostSet::EMPTY, &mut fx.rng)
                    .expect("free record");
            fx.z.set_busy(r, busy);
            refs.push(r);
        }
        fx.z.set_supply(s(GOLD), 10);
        refs
    }

    /// Capacity row of the in-play records: when all of them are pinned (busy, a pending host, or the
    /// card that played one), `enter_play` refuses and nothing changes; once one can be settled,
    /// it is.
    #[test]
    fn enter_play_settles_a_record_or_refuses_when_every_record_is_pinned() {
        let mut fx = Fx::new();
        let refs = fill_play(&mut fx, true);
        let before = (fx.z, fx.rng);
        assert_eq!(fx.z.enter_play(&fx.k, P0, s(GOLD), Loc::Supply, HostSet::EMPTY, &mut fx.rng), None);
        assert_eq!((fx.z, fx.rng), before, "all busy: nothing moved");

        fx.z.set_busy(refs[5], false);
        let hosts = HostSet::of(Some(refs[5]));
        assert_eq!(
            fx.z.enter_play(&fx.k, P0, s(GOLD), Loc::Supply, hosts, &mut fx.rng),
            None,
            "a pending host is pinned"
        );
        fx.z.keep(refs[5], refs[6]);
        fx.z.set_busy(refs[6], false);
        assert_eq!(
            fx.z.enter_play(&fx.k, P0, s(GOLD), Loc::Supply, hosts, &mut fx.rng),
            None,
            "the card that played a pending host"
        );

        let census = fx.z.census();
        fx.z.set_busy(refs[9], false);
        let r = fx.z.enter_play(&fx.k, P0, s(GOLD), Loc::Supply, hosts, &mut fx.rng).expect("record 9 settles");
        assert_eq!(r.ix(), 9);
        assert!(fx.z.find(refs[9]).is_none(), "the settled record's handle is stale");
        assert_eq!(fx.z.play.settled[0], counts(&[(9, 1)]));
        assert_eq!(fx.z.size(Loc::InPlay(P0)), IN_PLAY_CAP as u16 + 1);
        let golds = (0..IN_PLAY_CAP).filter(|i| i % KINDS == GOLD).count() as u8;
        assert_eq!(fx.z.count(Loc::InPlay(P0), s(GOLD)), golds + 1, "the filled records of Gold and the new one");
        assert_eq!(fx.z.census(), census);
    }

    /// A card another card played, and the card that played it, keep their identity only while
    /// one of them is busy or hosts a pending effect. The rule before kept both until Clean-up
    /// (`keeps` pinned them), so a Throne Room and its Village filled two records for the turn.
    #[test]
    fn a_player_and_its_card_settle_once_neither_is_busy_or_a_host() {
        let mut fx = Fx::new();
        let refs = fill_play(&mut fx, true);
        let enter = |fx: &mut Fx, hosts: HostSet| {
            fx.z.enter_play(&fx.k, P0, s(GOLD), Loc::Supply, hosts, &mut fx.rng).map(PlayRef::ix)
        };
        fx.z.keep(refs[10], refs[11]);
        fx.z.set_busy(refs[11], false);
        assert_eq!(enter(&mut fx, HostSet::EMPTY), None, "the player of a busy card");
        fx.z.set_busy(refs[10], false);
        assert_eq!(enter(&mut fx, HostSet::of(Some(refs[10]))), None, "a host and the card that played it");
        assert_eq!(fx.z.records(HostSet::EMPTY), (IN_PLAY_CAP, IN_PLAY_CAP - 2));
        assert_eq!(enter(&mut fx, HostSet::EMPTY), Some(10), "the played card, done and no host");
        assert_eq!(enter(&mut fx, HostSet::EMPTY), Some(11), "the player, its card gone");
        fx.z.set_busy(refs[3], false);
        fx.z.keep(refs[3], refs[4]);
        assert_eq!(enter(&mut fx, HostSet::EMPTY), Some(3), "a busy player's finished card");
        assert_eq!(fx.z.play.settled[0], counts(&[(3, 1), (10, 1), (11, 1)]));
    }

    /// Capacity row of the records set aside for the game: 4, then `Inherit` does nothing.
    #[test]
    fn inherit_refuses_when_the_kept_aside_records_are_full() {
        let mut fx = Fx::new();
        for _ in 0..4 {
            assert_eq!(fx.apply(P0, Move::Inherit(s(8))).moved, 1);
        }
        let before = fx.z;
        assert_eq!(fx.apply(P1, Move::Inherit(s(8))), NOTHING);
        assert_eq!(fx.z, before);
    }

    /// `PlayRef::gen` wraps after 256 uses of one record: no panic, and a fresh handle works.
    #[test]
    fn a_record_used_more_than_256_times_wraps_its_generation() {
        let mut fx = Fx::new();
        for _ in 0..300 {
            let r = fx.z.enter_play(&fx.k, P0, s(SILVER), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("record 0");
            assert_eq!(r.ix(), 0);
            assert_eq!(fx.apply(P0, Move::LeavePlay(r, Loc::Supply)).moved, 1);
            assert!(fx.z.find(r).is_none());
        }
    }

    #[test]
    fn outcome_counts_stop_at_255() {
        let mut fx = Fx::new();
        fx.om(P0).discard = counts(&[(COPPER, 200), (SILVER, 100)]);
        assert_eq!(fx.apply(P0, Move::RevealDiscard).moved, 255);
    }

    // --- The verb table (design document, 移動の動詞と見た印): one test per row, named by the
    // row's first column. Each checks source, destination, who learns the card, and the seen
    // marks of both zones afterwards.

    /// Row `draw`: deck top to hand, seen by the owner. The other player learns the card only
    /// when they had seen that position, or control the turn.
    #[test]
    fn row_draw() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 2)], &[(GOLD, Seen::BOTH), (SILVER, owner_only())]);
        let o = fx.apply(P0, Move::Draw);
        assert_eq!(o, outcome(1, Some(s(SILVER))));
        assert_eq!(fx.o(P0).hand, counts(&[(SILVER, 1)]));
        assert_eq!(fx.o(P0).hand_seen, Counts::default(), "P1 never saw the Silver");
        assert_eq!(fx.z.size(Loc::Deck(P0)), 3);
        fx.apply(P0, Move::Draw);
        assert_eq!(fx.o(P0).hand_seen, counts(&[(GOLD, 1)]), "P1 had seen the Gold on top");
        let o = fx.apply(P0, Move::Draw);
        assert_eq!(o.card, Some(s(COPPER)), "an unknown position is drawn from the pool");
        assert_eq!(fx.o(P0).hand_seen, counts(&[(GOLD, 1)]));
        fx.possessed(P0, Move::Draw);
        assert_eq!(fx.o(P0).hand_seen, counts(&[(GOLD, 1), (COPPER, 1)]), "the possessor sees the draw");
    }

    /// Row `look_top`: the top positions are fixed and known to the owner; nothing moves.
    #[test]
    fn row_look_top() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 3)], &[(GOLD, Seen::BOTH)]);
        assert_eq!(fx.apply(P0, Move::Look(2)), outcome(2, Some(s(GOLD))));
        assert_eq!(fx.cell(P0, 0), Some((s(GOLD), Seen::BOTH)));
        assert_eq!(fx.cell(P0, 1), Some((s(COPPER), owner_only())));
        assert_eq!(fx.cell(P0, 2), None, "the third position is still unknown");
        assert_eq!(fx.z.size(Loc::Deck(P0)), 4);
        assert_eq!(fx.o(P0).deck.pool, counts(&[(COPPER, 2)]));
        assert_eq!(fx.z.known_top(P0, 1), Some(s(COPPER)));
        fx.possessed(P0, Move::Look(3));
        assert_eq!(fx.cell(P0, 2), Some((s(COPPER), Seen::BOTH)), "the possessor looks too");
    }

    /// Row `reveal`, `reveal_hand`: the card stays in hand and both know it. A reveal marks one
    /// copy of its kind at most, however often the kind is shown.
    #[test]
    fn row_reveal_and_reveal_hand() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(COPPER, 2), (ESTATE, 1)]);
        assert_eq!(fx.apply(P0, Move::Reveal(s(COPPER))), outcome(1, Some(s(COPPER))));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]));
        fx.apply(P0, Move::Reveal(s(COPPER)));
        fx.apply(P0, Move::Reveal(s(COPPER)));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]), "showing a kind again proves no second copy");
        assert_eq!(fx.apply(P0, Move::Reveal(s(GOLD))), NOTHING, "no Gold in hand");
        assert_eq!(fx.apply(P0, Move::RevealHand).moved, 3);
        assert_eq!(fx.o(P0).hand_seen, fx.o(P0).hand);
        fx.apply(P0, Move::Reveal(s(COPPER)));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 2), (ESTATE, 1)]), "a reveal never lowers a mark");
        assert_eq!(fx.o(P0).hand, counts(&[(COPPER, 2), (ESTATE, 1)]));
    }

    /// Two hands that differ only in how many Golds they hold, each showing a Gold twice. The
    /// other player saw the same thing in both, so the marks must not tell the hands apart.
    #[test]
    fn showing_one_kind_twice_proves_one_copy_whatever_the_hand_holds() {
        let marks = |golds: u8| {
            let mut fx = Fx::new();
            fx.om(P0).hand = counts(&[(GOLD, golds), (COPPER, 1)]);
            fx.apply(P0, Move::Reveal(s(GOLD)));
            fx.apply(P0, Move::Reveal(s(GOLD)));
            fx.o(P0).hand_seen
        };
        assert_eq!(marks(1), marks(2), "one Gold in hand, then two");
        assert_eq!(marks(2), counts(&[(GOLD, 1)]));
    }

    /// Row `reveal_top`: deck top to the open face-up group, public.
    #[test]
    fn row_reveal_top() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(ESTATE, 1)], &[(SILVER, owner_only())]);
        assert_eq!(fx.apply(P0, Move::RevealTop), outcome(1, Some(s(SILVER))));
        assert_eq!(fx.o(P0).aside, counts(&[(SILVER, 1)]));
        assert_eq!(fx.apply(P0, Move::RevealTop).card, Some(s(ESTATE)));
        assert_eq!(fx.o(P0).aside, counts(&[(SILVER, 1), (ESTATE, 1)]));
        assert_eq!(fx.z.size(Loc::Deck(P0)), 0);
    }

    /// Row `reveal_in_place`: the top positions become known to both and stay.
    #[test]
    fn row_reveal_in_place() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 2)], &[(GOLD, owner_only())]);
        assert_eq!(fx.apply(P0, Move::RevealInPlace(2)), outcome(2, Some(s(GOLD))));
        assert_eq!(fx.cell(P0, 0), Some((s(GOLD), Seen::BOTH)));
        assert_eq!(fx.cell(P0, 1), Some((s(COPPER), Seen::BOTH)));
        assert_eq!(fx.cell(P0, 2), None);
        assert_eq!(fx.z.size(Loc::Deck(P0)), 3);
    }

    /// Row `top_to_hand`: deck top to hand, shown, so the hand mark goes up.
    #[test]
    fn row_top_to_hand() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 1)], &[]);
        assert_eq!(fx.apply(P0, Move::TopToHand), outcome(1, Some(s(COPPER))));
        assert_eq!(fx.o(P0).hand, counts(&[(COPPER, 1)]));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]));
    }

    /// Row `shown_to_hand`: one shown card to hand by its kind, shown. The others keep their places
    /// and their marks, and nothing moves while one of the cards named is hidden from a player.
    #[test]
    fn row_shown_to_hand() {
        let top = [(GOLD, Seen::BOTH), (SILVER, Seen::BOTH), (COPPER, Seen::BOTH)];
        let mut fx = Fx::new();
        fx.deck(P0, &[(ESTATE, 1)], &top);
        assert_eq!(fx.apply(P0, Move::ShownToHand(s(ESTATE), 3)), NOTHING);
        assert_eq!(fx.apply(P0, Move::ShownToHand(s(SILVER), 1)), NOTHING, "not among those named");
        assert_eq!(fx.apply(P0, Move::ShownToHand(s(SILVER), 4)), NOTHING, "the fourth is unknown");
        assert_eq!(fx.apply(P0, Move::ShownToHand(s(SILVER), 3)), outcome(1, Some(s(SILVER))));
        assert_eq!((fx.o(P0).hand, fx.o(P0).hand_seen), (counts(&[(SILVER, 1)]), counts(&[(SILVER, 1)])));
        assert_eq!([0, 1].map(|i| fx.cell(P0, i)), [COPPER, GOLD].map(|k| Some((s(k), Seen::BOTH))));
        assert_eq!(fx.z.size(Loc::Deck(P0)), 3);

        let mut fx = Fx::new();
        fx.deck(P0, &[], &[(GOLD, owner_only()), (SILVER, Seen::BOTH)]);
        assert_eq!(fx.apply(P0, Move::ShownToHand(s(SILVER), 2)), NOTHING, "the place would tell of the Gold");
    }

    /// Row `aside_to_hand`: a card of the open group to hand, public.
    #[test]
    fn row_aside_to_hand() {
        let mut fx = Fx::new();
        fx.om(P0).aside = counts(&[(COPPER, 2), (GOLD, 1)]);
        assert_eq!(fx.apply(P0, Move::AsideToHand(s(GOLD))), outcome(1, Some(s(GOLD))));
        assert_eq!((fx.o(P0).hand, fx.o(P0).hand_seen), (counts(&[(GOLD, 1)]), counts(&[(GOLD, 1)])));
        assert_eq!(fx.o(P0).aside, counts(&[(COPPER, 2)]));
        assert_eq!(fx.apply(P0, Move::AsideToHand(s(GOLD))), NOTHING);
    }

    /// Row `discard_from_top`: the positions named, at once and public; the others keep their
    /// places and marks, and either card discarded can end on top.
    #[test]
    fn row_discard_from_top() {
        let tops: std::collections::BTreeSet<_> = (0..32)
            .map(|seed| {
                let mut fx = Fx::new();
                fx.rng = Rng::new(seed);
                fx.deck(P0, &[(ESTATE, 1)], &[(SILVER, Seen::BOTH), (GOLD, Seen::BOTH), (COPPER, Seen::BOTH)]);
                assert_eq!(fx.apply(P0, Move::DiscardFromTop(0b101)).moved, 2);
                assert_eq!(fx.o(P0).discard_seen, counts(&[(COPPER, 1), (SILVER, 1)]));
                assert_eq!((fx.cell(P0, 0), fx.o(P0).deck.len()), (Some((s(GOLD), Seen::BOTH)), 2));
                fx.o(P0).discard_top
            })
            .collect();
        assert_eq!(tops, [COPPER, SILVER].map(|k| Some(s(k))).into());
    }

    /// Row `reveal_discard`: every card in the discard pile becomes seen by both.
    #[test]
    fn row_reveal_discard() {
        let mut fx = Fx::new();
        fx.om(P0).discard = counts(&[(COPPER, 3), (GOLD, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        assert_eq!(fx.apply(P0, Move::RevealDiscard).moved, 4);
        assert_eq!(fx.o(P0).discard_seen, counts(&[(COPPER, 3), (GOLD, 1)]));
        assert_eq!(fx.o(P0).discard, counts(&[(COPPER, 3), (GOLD, 1)]));
    }

    /// Row `look_discard`: the owner looks through the discard pile. The owner knew it already,
    /// so nothing changes; in a possessed turn the possessor, the other player, learns every
    /// card (Dominion-Alchemy-Rules p.5).
    #[test]
    fn row_look_discard() {
        let mut fx = Fx::new();
        fx.om(P0).discard = counts(&[(COPPER, 3), (GOLD, 1)]);
        fx.om(P0).discard_seen = counts(&[(GOLD, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        let before = *fx.o(P0);
        assert_eq!(fx.apply(P0, Move::LookDiscard).moved, 4);
        assert_eq!(*fx.o(P0), before, "its own turn: the other player learns nothing");
        assert_eq!(fx.possessed(P0, Move::LookDiscard).moved, 4);
        assert_eq!(fx.o(P0).discard_seen, counts(&[(COPPER, 3), (GOLD, 1)]), "the possessor learns the pile");
        assert_eq!(fx.o(P0).discard, before.discard);
    }

    /// Row `gain`: Supply to discard pile (the new public top), hand, or deck top; public.
    #[test]
    fn row_gain() {
        let mut fx = Fx::new();
        assert_eq!(fx.apply(P0, Move::Gain(s(GOLD), GainTo::Discard)), outcome(1, Some(s(GOLD))));
        assert_eq!(fx.o(P0).discard_seen, counts(&[(GOLD, 1)]));
        assert_eq!(fx.o(P0).discard_top, Some(s(GOLD)));
        fx.apply(P0, Move::Gain(s(SILVER), GainTo::Hand));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(SILVER, 1)]));
        fx.apply(P0, Move::Gain(s(SILVER), GainTo::DeckTop));
        assert_eq!(fx.cell(P0, 0), Some((s(SILVER), Seen::BOTH)));
        assert_eq!(fx.z.count(Loc::Supply, s(SILVER)), 18);
        assert_eq!(fx.z.count(Loc::Supply, s(GOLD)), 14);
    }

    /// Row `trash`, `trash_selected`, `trash_from_deck`: any zone to the trash, public. In a
    /// possessed turn the owner's cards are set aside instead.
    #[test]
    fn row_trash_trash_selected_trash_from_deck() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(COPPER, 2), (ESTATE, 2)]);
        fx.om(P0).hand_seen = counts(&[(COPPER, 1), (ESTATE, 1)]);
        assert_eq!(fx.apply(P0, Move::Trash(s(COPPER), Loc::Hand(P0))), outcome(1, Some(s(COPPER))));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(ESTATE, 1)]), "a public departure drops only its own kind");
        assert_eq!(fx.z.count(Loc::Trash, s(COPPER)), 1);

        fx.z.select(Loc::Hand(P0), s(COPPER));
        fx.z.select(Loc::Hand(P0), s(ESTATE));
        fx.z.select(Loc::Hand(P0), s(ESTATE));
        fx.z.select(Loc::Hand(P0), s(ESTATE));
        assert_eq!(fx.z.selected(P0), &counts(&[(COPPER, 1), (ESTATE, 2)]), "no more marks than cards");
        assert_eq!(fx.apply(P0, Move::TrashMany(Loc::Hand(P0))).moved, 3);
        assert_eq!(fx.z.count(Loc::Trash, s(ESTATE)), 2);
        assert_eq!(fx.o(P0).hand, Counts::default());
        assert_eq!(fx.o(P0).hand_seen, Counts::default());
        assert_eq!(fx.o(P0).selected, Counts::default(), "the bulk move takes the selection");

        fx.deck(P0, &[(COPPER, 1)], &[(GOLD, owner_only()), (SILVER, Seen::BOTH)]);
        assert_eq!(fx.apply(P0, Move::TrashFromDeck(1)), outcome(1, Some(s(GOLD))));
        assert_eq!(fx.cell(P0, 0), Some((s(SILVER), Seen::BOTH)), "the position above keeps its place");
        assert_eq!(fx.z.size(Loc::Deck(P0)), 2);
        assert_eq!(fx.z.count(Loc::Trash, s(GOLD)), 1);

        fx.possessed(P0, Move::TrashFromDeck(0));
        assert_eq!(fx.o(P0).possessed_trash, counts(&[(SILVER, 1)]), "set aside in a possessed turn");
        assert_eq!(fx.z.count(Loc::Trash, s(SILVER)), 0);
    }

    /// Row `discard`, `discard_from_deck`: one card to the discard pile, public; it is the top.
    #[test]
    fn row_discard_discard_from_deck() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(COPPER, 1), (ESTATE, 1)]);
        fx.om(P0).hand_seen = counts(&[(COPPER, 1), (ESTATE, 1)]);
        assert_eq!(fx.apply(P0, Move::Discard(s(ESTATE), Loc::Hand(P0))), outcome(1, Some(s(ESTATE))));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]));
        assert_eq!(fx.o(P0).discard_seen, counts(&[(ESTATE, 1)]));
        assert_eq!(fx.o(P0).discard_top, Some(s(ESTATE)));
        fx.deck(P0, &[(GOLD, 1)], &[]);
        assert_eq!(fx.apply(P0, Move::DiscardFromDeck(0)), outcome(1, Some(s(GOLD))));
        assert_eq!(fx.o(P0).discard, counts(&[(ESTATE, 1), (GOLD, 1)]));
        assert_eq!(fx.o(P0).discard_seen, counts(&[(ESTATE, 1), (GOLD, 1)]));
        assert_eq!(fx.o(P0).discard_top, Some(s(GOLD)));
    }

    /// Row `discard_selected`: the number is public; one of the cards, drawn by `Chance`, is the
    /// public top; the rest move as the owner's. Every kind has at least 3 marks, so a public
    /// departure (one mark of its kind) and a hidden one (one mark of every kind) differ.
    #[test]
    fn row_discard_selected() {
        let mut tops = Counts::default();
        for seed in 0..40 {
            let mut fx = Fx::new();
            fx.rng = Rng::new(seed);
            fx.om(P0).hand = counts(&[(COPPER, 4), (SILVER, 3), (ESTATE, 4)]);
            fx.om(P0).hand_seen = counts(&[(COPPER, 4), (SILVER, 3), (ESTATE, 3)]);
            for k in [COPPER, SILVER, ESTATE] {
                fx.z.select(Loc::Hand(P0), s(k));
            }
            let o = fx.apply(P0, Move::DiscardMany(Loc::Hand(P0)));
            let top = o.card.expect("a top");
            tops.add(top);
            assert_eq!(o.moved, 3);
            assert_eq!(fx.o(P0).hand, counts(&[(COPPER, 3), (SILVER, 2), (ESTATE, 3)]));
            assert_eq!(fx.o(P0).discard, counts(&[(COPPER, 1), (SILVER, 1), (ESTATE, 1)]));
            assert_eq!(fx.o(P0).discard_top, Some(top));
            assert_eq!(fx.o(P0).discard_seen, counts(&[(top.index(), 1)]), "only the top is known");
            // The top left in public, the other two hidden: its kind drops by 1 + 2, others by 2.
            let mut expect = counts(&[(COPPER, 4), (SILVER, 3), (ESTATE, 3)]);
            expect.forget(top);
            expect.forget_one_of_each();
            expect.forget_one_of_each();
            assert_eq!(fx.o(P0).hand_seen, expect, "seed {seed}, top {top:?}");
            assert_eq!(fx.o(P0).selected, Counts::default());
        }
        assert_eq!(tops.iter().count(), 3, "each kind was the top for some seed: {tops:?}");
    }

    /// Row `discard_aside`, `discard_aside_of`: the open group, or its cards of the kinds the step
    /// names, to the discard pile at once; public; the top drawn from them.
    #[test]
    fn row_discard_aside_discard_aside_of() {
        let mut fx = Fx::new();
        fx.om(P0).aside = counts(&[(8, 2), (COPPER, 1)]);
        let o = fx.apply(P0, Move::DiscardAside(1 << 8));
        assert_eq!(o, outcome(2, Some(s(8))));
        assert_eq!(fx.o(P0).aside, counts(&[(COPPER, 1)]));
        assert_eq!(fx.o(P0).discard_seen, counts(&[(8, 2)]));
        assert_eq!(fx.o(P0).discard_top, Some(s(8)));
        assert_eq!(fx.apply(P0, Move::DiscardAside(u64::MAX)).moved, 1);
        assert_eq!(fx.o(P0).discard, counts(&[(8, 2), (COPPER, 1)]));
        assert_eq!(fx.o(P0).aside, Counts::default());
    }

    /// Row `shuffle_aside_into_deck`: the group and every deck position become unknown positions.
    #[test]
    fn row_shuffle_aside_into_deck() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 2)], &[(GOLD, Seen::BOTH)]);
        fx.om(P0).aside = counts(&[(SILVER, 2)]);
        assert_eq!(fx.apply(P0, Move::ShuffleAsideIntoDeck).moved, 2);
        let d = fx.o(P0).deck;
        assert_eq!(d.len(), 5);
        assert!(d.cells().iter().all(|c| c.card().is_none()), "every position unknown");
        assert_eq!(d.pool, counts(&[(COPPER, 2), (SILVER, 2), (GOLD, 1)]));
        assert_eq!(fx.o(P0).aside, Counts::default());
    }

    /// Row `deck_to_discard`: hidden. Only positions the other player had seen are known to have
    /// gone; the top of the pile is drawn from the cards moved. Two seen kinds, so whatever the
    /// top, at least one mark comes only from the seen positions.
    #[test]
    fn row_deck_to_discard() {
        let mut tops = Counts::default();
        for seed in 0..40 {
            let mut fx = Fx::new();
            fx.rng = Rng::new(seed);
            fx.deck(P0, &[(COPPER, 2)], &[(ESTATE, owner_only()), (GOLD, Seen::BOTH), (SILVER, Seen::BOTH)]);
            let o = fx.apply(P0, Move::DeckToDiscard);
            assert_eq!(o.moved, 5);
            let top = o.card.expect("a top");
            tops.add(top);
            assert_eq!(fx.o(P0).discard, counts(&[(COPPER, 2), (SILVER, 1), (ESTATE, 1), (GOLD, 1)]));
            let mut expect = counts(&[(SILVER, 1), (GOLD, 1)]);
            if expect.get(top) == 0 {
                expect.add(top);
            }
            assert_eq!(fx.o(P0).discard_seen, expect, "seed {seed}, top {top:?}");
            assert_eq!(fx.o(P0).discard_top, Some(top));
            assert_eq!(fx.o(P0).deck, Deck::EMPTY);
        }
        assert_eq!(tops.iter().count(), 4, "each kind was the top for some seed: {tops:?}");
    }

    /// Row `topdeck`: hand to deck top, seen by the owner only, always.
    #[test]
    fn row_topdeck() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(COPPER, 2), (GOLD, 1)]);
        fx.om(P0).hand_seen = counts(&[(COPPER, 2), (GOLD, 1)]);
        assert_eq!(fx.apply(P0, Move::Topdeck(s(GOLD))), outcome(1, Some(s(GOLD))));
        assert_eq!(fx.cell(P0, 0), Some((s(GOLD), owner_only())));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]), "every kind it could have been drops");
        fx.possessed(P0, Move::Topdeck(s(COPPER)));
        assert_eq!(fx.cell(P0, 0), Some((s(COPPER), Seen::BOTH)), "the possessor sees it");
    }

    /// Row `reveal_topdeck`: hand to deck top, shown on the way.
    #[test]
    fn row_reveal_topdeck() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(COPPER, 2), (ESTATE, 1)]);
        fx.om(P0).hand_seen = counts(&[(COPPER, 1), (ESTATE, 1)]);
        fx.apply(P0, Move::RevealTopdeck(s(ESTATE)));
        assert_eq!(fx.cell(P0, 0), Some((s(ESTATE), Seen::BOTH)));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]));
        assert_eq!(fx.o(P0).hand, counts(&[(COPPER, 2)]));
    }

    /// Row `discard_to_deck`: discard pile to deck top, seen by the owner; the top of the pile
    /// stays, and nothing is asked of `Chance`.
    #[test]
    fn row_discard_to_deck() {
        let mut fx = Fx::new();
        fx.om(P0).discard = counts(&[(COPPER, 3), (GOLD, 1)]);
        fx.om(P0).discard_seen = counts(&[(COPPER, 2), (GOLD, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        let rng = fx.rng;
        assert_eq!(fx.apply(P0, Move::DiscardToDeck(s(COPPER))), outcome(1, Some(s(COPPER))));
        assert_eq!(fx.cell(P0, 0), Some((s(COPPER), owner_only())));
        assert_eq!(fx.o(P0).discard, counts(&[(COPPER, 2), (GOLD, 1)]));
        assert_eq!((fx.o(P0).discard_top, fx.rng), (Some(s(GOLD)), rng));
        assert_eq!(fx.o(P0).discard_seen, counts(&[(COPPER, 1), (GOLD, 1)]), "a hidden departure; the top shows");
    }

    /// The last of the top's kind goes to the deck: everybody sees that the top has gone, so the
    /// other player knows the deck's top card, and no mark on another kind goes. The new top is one
    /// of the cards left, each of them for some seed. The only card of a pile leaves none.
    #[test]
    fn the_last_of_the_top_s_kind_is_known_where_it_went() {
        let mut tops = Counts::default();
        for seed in 0..50 {
            let mut fx = Fx::new();
            fx.rng = Rng::new(seed);
            fx.om(P0).discard = counts(&[(COPPER, 3), (SILVER, 2), (GOLD, 1)]);
            fx.om(P0).discard_seen = counts(&[(COPPER, 2), (GOLD, 1)]);
            fx.om(P0).discard_top = Some(s(GOLD));
            fx.apply(P0, Move::DiscardToDeck(s(GOLD)));
            assert_eq!(fx.cell(P0, 0), Some((s(GOLD), Seen::BOTH)));
            let top = fx.o(P0).discard_top.expect("five cards are left");
            let seen = counts(&[(COPPER, 2)]);
            assert_eq!(fx.o(P0).discard_seen, if top == s(COPPER) { seen } else { seen.with(top, 1) });
            tops.add(top);
        }
        assert_eq!(tops.iter().map(|(k, _)| k).collect::<Vec<_>>(), [s(COPPER), s(SILVER)]);

        let mut fx = Fx::new();
        fx.om(P0).discard = counts(&[(GOLD, 1)]);
        fx.om(P0).discard_seen = counts(&[(GOLD, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        fx.apply(P0, Move::DiscardToDeck(s(GOLD)));
        assert_eq!((fx.cell(P0, 0), fx.o(P0).discard_top), (Some((s(GOLD), Seen::BOTH)), None));
    }

    /// Several cards trashed from the discard pile at once: the top stays when one of its kind is
    /// left, and otherwise `Chance` is asked once, after all have left, for one of the cards left.
    #[test]
    fn cards_that_leave_the_discard_pile_together_leave_one_top() {
        struct Asked(Vec<Counts>);
        impl Chance for Asked {
            fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
                self.0.push(*ev.pool);
                ev.nth(0)
            }

            fn fate(&mut self, _: FateDeck, _: u16) -> u8 {
                unreachable!("no Boon and no Hex")
            }
        }
        for golds in [1, 2] {
            let mut fx = Fx::new();
            fx.om(P0).discard = counts(&[(COPPER, 3), (SILVER, 3), (GOLD, 2), (ESTATE, 3)]);
            fx.om(P0).discard_seen = counts(&[(GOLD, 1)]);
            fx.om(P0).discard_top = Some(s(GOLD));
            for (k, n) in [(COPPER, 2), (SILVER, 2), (GOLD, golds), (ESTATE, 2)] {
                (0..n).for_each(|_| fx.z.select(Loc::Discard(P0), s(k)));
            }
            let mut asked = Asked(Vec::new());
            fx.z.apply(&fx.k, P0, P0, Move::TrashMany(Loc::Discard(P0)), &mut asked);
            let left = counts(&[(COPPER, 1), (SILVER, 1), (GOLD, 2 - golds), (ESTATE, 1)]);
            let (top, asks) = if golds == 1 { (GOLD, vec![]) } else { (COPPER, vec![left]) };
            assert_eq!((fx.o(P0).discard, asked.0), (left, asks));
            assert_eq!((fx.o(P0).discard_top, fx.o(P0).discard_seen), (Some(s(top)), counts(&[(top, 1)])));
        }
    }

    /// Row `discard_to_deck_shown`: a named card from the discard pile to deck top, public.
    #[test]
    fn row_discard_to_deck_shown() {
        let mut fx = Fx::new();
        fx.om(P0).discard = counts(&[(COPPER, 2)]);
        fx.om(P0).discard_seen = counts(&[(COPPER, 2)]);
        fx.om(P0).discard_top = Some(s(COPPER));
        fx.apply(P0, Move::DiscardToDeckShown(s(COPPER), 1));
        assert_eq!(fx.cell(P0, 0), Some((s(COPPER), Seen::BOTH)));
        assert_eq!(fx.o(P0).discard_seen, counts(&[(COPPER, 1)]));
        fx.apply(P0, Move::DiscardToDeckShown(s(COPPER), 1));
        assert_eq!(fx.o(P0).discard_top, None, "an empty pile has no top");
        assert_eq!(fx.o(P0).discard_seen, Counts::default());
    }

    /// Row `discard_to_hand`: a card from the discard pile to hand, public. Taken from under the
    /// top, it leaves the top where it is.
    #[test]
    fn row_discard_to_hand() {
        let mut fx = Fx::new();
        let hand = fx.o(P0).hand;
        fx.om(P0).discard = counts(&[(COPPER, 1), (GOLD, 1)]);
        fx.om(P0).discard_seen = counts(&[(GOLD, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        assert_eq!(fx.apply(P0, Move::DiscardToHand(s(COPPER), true)), outcome(1, Some(s(COPPER))));
        assert_eq!(fx.o(P0).hand.get(s(COPPER)), hand.get(s(COPPER)) + 1);
        assert_eq!(fx.o(P0).hand_seen.get(s(COPPER)), 1, "the other player saw it come");
        assert_eq!((fx.o(P0).discard_top, fx.o(P0).discard.total()), (Some(s(GOLD)), 1));
        assert_eq!(fx.apply(P0, Move::DiscardToHand(s(COPPER), true)), NOTHING, "none is left");
        // Unshown, a card from under the top stays the owner's; the top, the last of its kind, is
        // known to both, for the pile shows another.
        let mut fx = Fx::new();
        fx.om(P0).discard = counts(&[(COPPER, 1), (GOLD, 1), (ESTATE, 1)]);
        fx.om(P0).discard_seen = counts(&[(GOLD, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        fx.apply(P0, Move::DiscardToHand(s(COPPER), false));
        assert_eq!(fx.o(P0).hand_seen.get(s(COPPER)), 0, "the other player saw nothing come");
        fx.apply(P0, Move::DiscardToHand(s(GOLD), false));
        assert_eq!(fx.o(P0).hand_seen.get(s(GOLD)), 1);
    }

    /// Two copies that go in one move leave one new top, and the other player learns of no card
    /// that lay on top between them. More than there are moves those there are.
    #[test]
    fn copies_put_on_the_deck_in_one_move_show_one_new_top() {
        for (n, seed) in [2, 5].into_iter().flat_map(|n| (0..20).map(move |seed| (n, seed))) {
            let mut fx = Fx::new();
            fx.rng = Rng::new(seed);
            fx.om(P0).discard = counts(&[(COPPER, 2), (GOLD, 1), (ESTATE, 1), (8, 1)]);
            fx.om(P0).discard_seen = counts(&[(COPPER, 1)]);
            fx.om(P0).discard_top = Some(s(COPPER));
            assert_eq!(fx.apply(P0, Move::DiscardToDeckShown(s(COPPER), n)), outcome(2, Some(s(COPPER))));
            assert_eq!([0, 1].map(|i| fx.cell(P0, i)), [Some((s(COPPER), Seen::BOTH)); 2]);
            let top = fx.o(P0).discard_top.expect("three cards are left");
            assert_eq!(fx.o(P0).discard_seen, Counts::default().with(top, 1));
        }
    }

    /// Row `set_aside`: hand to the open face-up group, public.
    #[test]
    fn row_set_aside() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(8, 1), (COPPER, 1)]);
        fx.om(P0).hand_seen = counts(&[(COPPER, 1)]);
        assert_eq!(fx.apply(P0, Move::SetAside(s(8))), outcome(1, Some(s(8))));
        assert_eq!(fx.o(P0).aside, counts(&[(8, 1)]));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]), "a public departure keeps other marks");
    }

    /// Row `place_known`: a known card moves up to a position; the other player forgets which
    /// of the passed positions holds what.
    #[test]
    fn row_place_known() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 1)], &[(ESTATE, Seen::BOTH), (GOLD, Seen::BOTH), (SILVER, owner_only())]);
        assert_eq!(fx.apply(P0, Move::PlaceKnown(s(ESTATE), 0, 3)), outcome(1, Some(s(ESTATE))));
        assert_eq!(fx.cell(P0, 0), Some((s(ESTATE), owner_only())));
        assert_eq!(fx.cell(P0, 1), Some((s(SILVER), owner_only())));
        assert_eq!(fx.cell(P0, 2), Some((s(GOLD), owner_only())));
        assert_eq!(fx.cell(P0, 3), None, "the unknown position below is untouched");
        let before = fx.z;
        assert_eq!(fx.apply(P0, Move::PlaceKnown(s(ESTATE), 0, 3)).moved, 1, "already there");
        assert_eq!(fx.z, before);
        assert_eq!(fx.apply(P0, Move::PlaceKnown(s(ESTATE), 1, 3)), NOTHING, "not at or below position 1");
        assert_eq!(fx.apply(P0, Move::PlaceKnown(s(GOLD), 0, 2)), NOTHING, "not among the cards put back");
    }

    /// Whichever of two cards goes on top, the other player's marks on both go, and on no card under
    /// them; to the player who controls the turn they stay. One card put back has no order.
    #[test]
    fn the_order_of_cards_put_back_shows_in_no_mark() {
        let marks = |card: usize, end: u8, controller: Player| {
            let mut fx = Fx::new();
            fx.deck(P0, &[], &[(COPPER, Seen::BOTH), (ESTATE, owner_only()), (GOLD, Seen::BOTH)]);
            let k = fx.k;
            fx.z.apply(&k, P0, controller, Move::PlaceKnown(s(card), 0, end), &mut fx.rng);
            assert_eq!(fx.cell(P0, 0).map(|(k, _)| k), Some(s(card)));
            [0, 1, 2].map(|i| fx.cell(P0, i).is_some_and(|(_, seen)| seen.by(P1)))
        };
        assert_eq!(marks(GOLD, 2, P0), [false, false, true], "the order kept");
        assert_eq!(marks(ESTATE, 2, P0), [false, false, true], "the order changed");
        assert_eq!((marks(GOLD, 2, P1), marks(ESTATE, 2, P1)), ([true, false, true], [false, true, true]));
        assert_eq!(marks(GOLD, 1, P0), [true, false, true]);
    }

    /// Row `使う、呼ぶ、酒場へ` (play, call, to the Tavern): into and out of play, public, with an
    /// identity record whose handle goes stale when the card leaves.
    #[test]
    fn row_play_call_to_tavern() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(8, 1), (COPPER, 1)]);
        fx.om(P0).hand_seen = counts(&[(COPPER, 1)]);
        let r = fx.z.enter_play(&fx.k, P0, s(8), Loc::Hand(P0), HostSet::EMPTY, &mut fx.rng).expect("played");
        assert_eq!(fx.o(P0).hand, counts(&[(COPPER, 1)]));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(COPPER, 1)]), "a public departure");
        assert_eq!(fx.z.find(r).map(|c| (c.card, c.owner, fx.z.play.busy.contains(r.ix()))), Some((s(8), P0, true)));
        assert_eq!(fx.apply(P0, Move::LeavePlay(r, Loc::Tavern(P0))), outcome(1, Some(s(8))));
        assert!(fx.z.find(r).is_none());
        assert_eq!(fx.apply(P0, Move::LeavePlay(r, Loc::Trash)), NOTHING, "a stale handle moves nothing");
        assert_eq!(fx.o(P0).tavern, counts(&[(8, 1)]));
        let called = fx.z.enter_play(&fx.k, P0, s(8), Loc::Tavern(P0), HostSet::EMPTY, &mut fx.rng).expect("called");
        assert_ne!(called, r);
        fx.apply(P0, Move::LeavePlay(called, Loc::Discard(P0)));
        assert_eq!((fx.o(P0).discard_seen, fx.o(P0).discard_top), (counts(&[(8, 1)]), Some(s(8))));
        let back =
            fx.z.enter_play(&fx.k, P0, s(8), Loc::Discard(P0), HostSet::EMPTY, &mut fx.rng).expect("from the pile");
        assert_eq!((fx.o(P0).discard_seen, fx.o(P0).discard_top), (Counts::default(), None));
        fx.possessed(P0, Move::LeavePlay(back, Loc::Trash));
        assert_eq!(fx.o(P0).possessed_trash, counts(&[(8, 1)]));
    }

    /// Row `シャッフル` (shuffle): the positions left are fixed first, seen by nobody, and the
    /// discard pile becomes unknown positions beneath them; its marks and top go.
    #[test]
    fn row_shuffle() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(GOLD, 2)], &[(SILVER, owner_only())]);
        fx.om(P0).discard = counts(&[(COPPER, 4)]);
        fx.om(P0).discard_seen = counts(&[(COPPER, 2)]);
        fx.om(P0).discard_top = Some(s(COPPER));
        assert_eq!(fx.apply(P0, Move::Shuffle), outcome(4, None));
        assert_eq!(fx.cell(P0, 0), Some((s(SILVER), owner_only())));
        assert_eq!(fx.cell(P0, 1), Some((s(GOLD), Seen::NOBODY)));
        assert_eq!(fx.cell(P0, 2), Some((s(GOLD), Seen::NOBODY)));
        for i in 3..7 {
            assert_eq!(fx.cell(P0, i), None, "position {i} is a shuffled card");
        }
        assert_eq!(fx.o(P0).deck.pool, counts(&[(COPPER, 4)]));
        assert_eq!(fx.z.known_top(P0, 1), None, "fixed but not seen by the owner");
        assert_eq!(
            (fx.o(P0).discard, fx.o(P0).discard_seen, fx.o(P0).discard_top),
            (Counts::default(), Counts::default(), None)
        );
    }

    /// Clean-up (added to the table by this unit): the hand and every card in play that does
    /// not stay, at once; the number is public, one card drawn by `Chance` is the public top,
    /// cards from play are public, the hand's other cards move as the owner's. The whole hand
    /// goes, so the other player's marks on it move to the discard pile.
    #[test]
    fn row_cleanup() {
        for seed in 0..20 {
            let mut fx = Fx::new();
            fx.rng = Rng::new(seed);
            fx.om(P0).hand = counts(&[(COPPER, 2), (ESTATE, 1)]);
            fx.om(P0).hand_seen = counts(&[(ESTATE, 1)]);
            let mut play = |k: usize| {
                fx.z.enter_play(&fx.k, P0, s(k), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record")
            };
            let throne = play(15);
            let caravan = play(8);
            let village = play(9);
            let other = fx.z.enter_play(&fx.k, P1, s(10), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record");
            fx.z.keep(caravan, throne);
            let o = fx.apply(P0, Move::Cleanup(HostSet::of(Some(caravan))));
            let top = o.card.expect("a top");
            assert_eq!(o.moved, 4, "the hand and the Village");
            assert!([COPPER, ESTATE, 9].contains(&top.index()));
            assert!(fx.z.find(caravan).is_some() && fx.z.find(throne).is_some(), "the host and what keeps it stay");
            assert!(fx.z.find(village).is_none());
            assert!(fx.z.find(other).is_some(), "the other player's cards are not touched");
            assert_eq!(fx.o(P0).discard, counts(&[(COPPER, 2), (ESTATE, 1), (9, 1)]));
            let mut expect = counts(&[(9, 1), (ESTATE, 1)]);
            if expect.get(top) == 0 {
                expect.add(top);
            }
            assert_eq!(fx.o(P0).discard_seen, expect, "the played card, the marked Estate, and the top");
            assert_eq!(fx.o(P0).discard_top, Some(top));
            assert_eq!((fx.o(P0).hand, fx.o(P0).hand_seen), (Counts::default(), Counts::default()));
        }
    }

    /// ReturnFromPlay: the owner's cards of one kind in play that do not stay, settled or not, go
    /// to their pile at once, in public. The hand, the discard pile and its top, other kinds,
    /// the other player's copies and the copies that stay are not touched.
    #[test]
    fn row_return_from_play() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(COPPER, 2), (9, 1)]);
        let mut play = |p: Player, k: usize| {
            fx.z.enter_play(&fx.k, p, s(k), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record")
        };
        let (gone, stays, village, theirs) = (play(P0, 8), play(P0, 8), play(P0, 9), play(P1, 8));
        fx.z.play.settled[P0.index()] = counts(&[(8, 1)]);
        let (supply, before) = (fx.z.count(Loc::Supply, s(8)), *fx.o(P0));
        let o = fx.apply(P0, Move::ReturnFromPlay(HostSet::of(Some(stays)), s(8)));
        assert_eq!(o, outcome(2, Some(s(8))), "one settled, one with a record");
        assert_eq!(fx.z.count(Loc::Supply, s(8)), supply + 2);
        assert!(fx.z.find(gone).is_none());
        assert!([stays, village, theirs].iter().all(|&r| fx.z.find(r).is_some()));
        assert_eq!(fx.z.count(Loc::InPlay(P0), s(8)), 1);
        assert_eq!(*fx.o(P0), before);
        let none = fx.apply(P0, Move::ReturnFromPlay(HostSet::of(Some(stays)), s(8)));
        assert_eq!(none, outcome(0, None));
    }

    /// Inherit (added to the table by this unit): a Supply card set aside for the game, public.
    #[test]
    fn row_inherit() {
        let mut fx = Fx::new();
        assert_eq!(fx.apply(P1, Move::Inherit(s(14))), outcome(1, Some(s(14))));
        assert_eq!(fx.z.kept_aside.as_slice(), &[Aside { card: s(14), owner: Some(P1), seen: Seen::BOTH }]);
        assert_eq!(fx.z.count(Loc::Supply, s(14)), 9);
    }

    /// `staying` (Clean-up): the hosts, and the cards that keep a host (`keep`), which played it
    /// directly. The card that played one of those does not stay (Seaside2nd p.3, the supplied
    /// page on the 2019 rule changes).
    #[test]
    fn staying_takes_the_hosts_and_the_cards_that_played_them_directly() {
        let mut fx = Fx::new();
        let mut play =
            |k: usize| fx.z.enter_play(&fx.k, P0, s(k), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record");
        let (tr1, tr2, caravan, village, loose) = (play(15), play(15), play(8), play(9), play(10));
        fx.z.keep(tr2, tr1);
        fx.z.keep(caravan, tr2);
        fx.z.keep(village, tr2);
        let stay = fx.z.staying(HostSet::of(Some(caravan))).bits();
        let bit = |r: PlayRef| 1u64 << r.ix();
        assert_eq!(stay, bit(caravan) | bit(tr2), "the outer Throne Room does not stay");
        assert_eq!(stay & (bit(village) | bit(loose) | bit(tr1)), 0);
        fx.apply(P0, Move::LeavePlay(tr2, Loc::Trash));
        assert_eq!(fx.z.staying(HostSet::of(Some(caravan))).bits(), bit(caravan), "a card gone keeps nothing");
    }

    /// The nearest case of a replay: a Caravan played by a Throne Room (`by`), then kept by two
    /// records that each replay it (Royal Carriage's shape, `kept`). The Caravan hosts a pending
    /// effect, and all three keepers stay with it.
    #[test]
    fn a_record_kept_by_a_throne_room_is_replayed_by_each_record_that_keeps_it() {
        let mut fx = Fx::new();
        let mut play =
            |k: usize| fx.z.enter_play(&fx.k, P0, s(k), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record");
        let (throne, caravan, first, second, loose) = (play(15), play(8), play(9), play(9), play(10));
        fx.z.keep(caravan, throne);
        assert_eq!(fx.z.keeping(), (0, 1));
        fx.z.keep(caravan, first);
        fx.z.keep(caravan, second);
        fx.z.keep(caravan, second);
        assert_eq!(fx.z.keeping(), (2, 1), "each replay is its own record's `kept`, none is lost");
        let bit = |r: PlayRef| 1u64 << r.ix();
        let stay = fx.z.staying(HostSet::of(Some(caravan))).bits();
        assert_eq!(stay, bit(caravan) | bit(throne) | bit(first) | bit(second));
        assert_eq!(stay & bit(loose), 0);
    }

    /// A record that plays two records again after others did (Specialist's two, each replayed by a
    /// Royal Carriage first): the first keeper of the second gives up its `by`, and all stay.
    #[test]
    fn a_record_that_replays_two_records_with_keepers_stays_for_both() {
        let mut fx = Fx::new();
        let mut play =
            |k: usize| fx.z.enter_play(&fx.k, P0, s(k), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record");
        let (first, second, one, other, twice) = (play(8), play(9), play(15), play(11), play(10));
        fx.z.keep(first, one);
        fx.z.keep(first, twice);
        fx.z.keep(second, other);
        fx.z.keep(second, twice);
        let bit = |r: PlayRef| 1u64 << r.ix();
        let stay = |r: PlayRef| fx.z.staying(HostSet::of(Some(r))).bits();
        assert_eq!(stay(first), bit(first) | bit(one) | bit(twice));
        assert_eq!(stay(second), bit(second) | bit(other) | bit(twice));
    }

    /// What `keep` refuses: two records that both play again two records or more of the same ones.
    /// The cards on the tree never make this call (the comment on `keep`); a unit that could widens
    /// `Played::kept`.
    #[test]
    #[should_panic(expected = "each keep two that have a keeper")]
    fn a_record_that_replays_two_records_with_keepers_stops_the_game() {
        let mut fx = Fx::new();
        let mut play =
            |k: usize| fx.z.enter_play(&fx.k, P0, s(k), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record");
        let (throne, first, second, third, replayer) = (play(15), play(8), play(9), play(11), play(10));
        for r in [first, second, third] {
            fx.z.keep(r, throne);
        }
        for r in [first, second, third] {
            fx.z.keep(r, replayer);
        }
    }

    /// A source that answers every draw with a kind the set lacks.
    struct Stale;

    impl Chance for Stale {
        fn card(&mut self, _: &DrawEvent<'_>) -> crate::chance::DrawPick {
            crate::chance::DrawPick(s(40))
        }

        fn fate(&mut self, _: crate::chance::FateDeck, _: u16) -> u8 {
            0
        }
    }

    /// A pick kept from another event cannot create a card: the lowest kind the set holds is
    /// taken instead.
    #[test]
    fn a_pick_the_set_lacks_takes_its_lowest_kind() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(SILVER, 1), (ESTATE, 2)], &[]);
        let census = fx.z.census();
        let drawn: Vec<_> = (0..3).map(|_| fx.z.apply(&fx.k, P0, P0, Move::Draw, &mut Stale).card).collect();
        assert_eq!(drawn, [Some(s(SILVER)), Some(s(ESTATE)), Some(s(ESTATE))]);
        assert_eq!(fx.z.census(), census);
    }

    // --- Bulk moves -----------------------------------------------------------------------

    /// A move from `Loc::Deck` takes only the top position, so a bulk move over the whole deck
    /// would count cards it cannot take and could show a top that never moved. Both bulk verbs
    /// refuse it and change nothing, the selection and the chance source included.
    #[test]
    fn bulk_moves_over_the_whole_deck_do_nothing() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(SILVER, 3)], &[(COPPER, Seen::BOTH)]);
        fx.z.select(Loc::Deck(P0), s(COPPER));
        fx.z.select(Loc::Deck(P0), s(SILVER));
        for m in [Move::DiscardMany(Loc::Deck(P0)), Move::TrashMany(Loc::Deck(P0))] {
            let before = (fx.z, fx.rng);
            assert_eq!(fx.apply(P0, m), NOTHING, "{m:?}");
            assert_eq!((fx.z, fx.rng), before, "{m:?} changed nothing");
        }
    }

    /// A pick from the window of deck positions the owner has seen (`Loc::DeckTop`). When a card
    /// leaves the window unseen, the other player cannot tell which position it came from, so
    /// the positions left in the window lose that player's marks. The position below the window
    /// keeps them, because the window shrinks by each card already taken. A trash shows every
    /// card, so it takes the marks of the kinds that left and no other.
    #[test]
    fn a_hidden_pick_from_a_seen_window_clears_the_marks_on_the_positions_left() {
        let both = |k: usize| (k, Seen::BOTH);
        let cells = [both(ESTATE), both(GOLD), both(SILVER), both(COPPER)];
        let window = Loc::DeckTop(P0, 3);
        for seed in 0..20 {
            for (picked, left) in [(&[SILVER, COPPER][..], Some(GOLD)), (&[GOLD, SILVER, COPPER][..], None)] {
                let mut fx = Fx::new();
                fx.rng = Rng::new(seed);
                fx.deck(P0, &[], &cells);
                for &k in picked {
                    fx.z.select(window, s(k));
                }
                assert_eq!(fx.apply(P0, Move::DiscardMany(window)).moved as usize, picked.len());
                let discarded = picked.iter().fold(Counts::default(), |c, &k| c.with(s(k), 1));
                assert_eq!(fx.o(P0).discard, discarded, "seed {seed}");
                let below = fx.z.size(Loc::Deck(P0)) as usize - 1;
                assert_eq!(fx.cell(P0, below), Some((s(ESTATE), Seen::BOTH)), "seed {seed}: below the window");
                if let Some(k) = left {
                    assert_eq!(fx.cell(P0, 0), Some((s(k), owner_only())), "seed {seed}: left in the window");
                }
            }
        }
        let mut fx = Fx::new();
        fx.deck(P0, &[], &cells);
        fx.z.select(window, s(SILVER));
        fx.z.select(window, s(COPPER));
        assert_eq!(fx.apply(P0, Move::TrashMany(window)).moved, 2);
        assert_eq!(fx.cell(P0, 0), Some((s(GOLD), Seen::BOTH)), "a public pick of other kinds");
        assert_eq!(fx.cell(P0, 1), Some((s(ESTATE), Seen::BOTH)));
    }

    /// The pile's top after Clean-up, a several-at-once discard and a discard of the set-aside
    /// group is drawn by `Chance` from the cards discarded, not fixed by slot (assumption,
    /// Q-0004), and nothing a player holds unseen by the other moves it. Each case discards 2, 1
    /// and 1 cards of three kinds. The base world holds none of those kinds in the places where
    /// each player keeps cards the other has not seen: the hand, the discard pile under its
    /// public top, the deck's unknown cells, and deck cells its owner alone has seen. Each other
    /// world puts discarded kinds in one of those places of one player and changes nothing
    /// else: every size, both public tops and every mark stay (Clean-up discards P0's whole
    /// hand, so there P0's hand is the case's own). The observation check reads no top that a
    /// face-up discard showed, so this test is what guards that rule. Over seeds 0 to 5,999 in
    /// each world, each kind's count must agree between each world and the base within 5
    /// standard deviations of the difference (`sqrt(2 * 6,000 * p * (1 - p))`), and be on top
    /// at least once and within 5 standard deviations of 6,000 times its share (binomial).
    /// Exact tails beyond those bands are at most 6.1e-7 per count, so a correct pick fails one
    /// of the 153 counts with probability below 1e-4 (union bound, as if the worlds drew
    /// independently; they share the seeds, so the engine's counts agree exactly).
    #[test]
    fn the_top_after_a_bulk_discard_is_drawn_by_chance_from_the_cards_discarded() {
        const N: u32 = 6_000;
        type Case = fn(&mut Fx);
        type Hidden = [&'static [(usize, u8)]; 4];
        const PLACES: [&str; 4] =
            ["hand", "discard pile under its public top", "unknown deck cells", "deck cells seen by its owner only"];
        const NONE: Hidden = [&[(GOLD, 1), (4, 1)], &[(GOLD, 1)], &[(GOLD, 2), (4, 1)], &[(GOLD, 1), (4, 1)]];
        const SOME: Hidden =
            [&[(COPPER, 1), (8, 1)], &[(COPPER, 1)], &[(SILVER, 2), (ESTATE, 1)], &[(COPPER, 1), (8, 1)]];
        let mut worlds = vec![(String::from("the base world"), [NONE; 2])];
        for p in [P0, P1] {
            for (i, place) in PLACES.iter().enumerate() {
                let mut w = [NONE; 2];
                w[p.index()][i] = SOME[i];
                worlds.push((format!("P{}'s {place}", p.index()), w));
            }
        }
        let hide = |fx: &mut Fx, hidden: &[Hidden; 2]| {
            for (p, [hand, pile, unknown, own]) in [P0, P1].into_iter().zip(hidden) {
                let mut cells = Vec::new();
                for &(k, n) in *own {
                    cells.extend((0..n).map(|_| (k, Seen::only(p))));
                }
                fx.om(p).hand = counts(hand);
                fx.om(p).discard = counts(pile).with(s(ESTATE), 1);
                fx.om(p).discard_seen = counts(&[(ESTATE, 1)]);
                fx.om(p).discard_top = Some(s(ESTATE));
                fx.deck(p, unknown, &cells);
            }
        };
        let cases: [(&str, [(usize, u32); 3], Case); 3] = [
            ("cleanup", [(COPPER, 2), (ESTATE, 1), (9, 1)], |fx| {
                fx.om(P0).hand = counts(&[(COPPER, 2), (ESTATE, 1)]);
                fx.z.enter_play(&fx.k, P0, s(9), Loc::Supply, HostSet::EMPTY, &mut fx.rng).expect("a record");
                fx.apply(P0, Move::Cleanup(HostSet::EMPTY));
            }),
            ("discard_selected", [(COPPER, 2), (SILVER, 1), (ESTATE, 1)], |fx| {
                fx.om(P0).hand.add_all(&counts(&[(COPPER, 2), (SILVER, 1), (ESTATE, 1)]));
                for k in [COPPER, COPPER, SILVER, ESTATE] {
                    fx.z.select(Loc::Hand(P0), s(k));
                }
                fx.apply(P0, Move::DiscardMany(Loc::Hand(P0)));
            }),
            ("discard_aside", [(8, 2), (COPPER, 1), (SILVER, 1)], |fx| {
                fx.om(P0).aside = counts(&[(8, 2), (COPPER, 1), (SILVER, 1)]);
                fx.apply(P0, Move::DiscardAside(u64::MAX));
            }),
        ];
        let within = |count: u32, p: f64| {
            let sd = (N as f64 * p * (1.0 - p)).sqrt();
            (count as f64 - N as f64 * p).abs() <= 5.0 * sd
        };
        let alike =
            |a: u32, b: u32, p: f64| (a as f64 - b as f64).abs() <= 5.0 * (2.0 * N as f64 * p * (1.0 - p)).sqrt();
        for (name, shares, case) in cases {
            let tops: Vec<[u32; KINDS]> = worlds
                .iter()
                .map(|(_, hidden)| {
                    let mut tops = [0u32; KINDS];
                    for seed in 0..N {
                        let mut fx = Fx::new();
                        hide(&mut fx, hidden);
                        fx.rng = Rng::new(u64::from(seed));
                        case(&mut fx);
                        tops[fx.o(P0).discard_top.expect("a top").index()] += 1;
                    }
                    tops
                })
                .collect();
            for ((place, _), t) in worlds.iter().zip(&tops).skip(1) {
                for k in 0..KINDS {
                    let p = shares.iter().find(|&&(x, _)| x == k).map_or(0.0, |&(_, c)| c as f64 / 4.0);
                    let (a, b) = (t[k], tops[0][k]);
                    assert!(
                        alike(a, b, p),
                        "{name}: the top depends on {place}: kind {k} on top {a} times with discarded kinds there and \
                         {b} times without, of {N}"
                    );
                }
            }
            for ((world, _), t) in worlds.iter().zip(&tops) {
                for (k, c) in shares {
                    assert!(t[k] > 0, "{name}, {world}: kind {k} never on top");
                    let n = t[k];
                    assert!(within(n, c as f64 / 4.0), "{name}, {world}: kind {k} on top {n} times of {N}");
                }
                let only = shares.iter().map(|&(k, _)| t[k]).sum::<u32>();
                assert_eq!(only, N, "{name}, {world}: only discarded kinds");
            }
        }
    }

    /// A pick window that ends without a bulk move: `clear_selected` drops the owner's
    /// selection, so a later pick counts every card again; nothing moves, the other player's
    /// marks on the hand stay, and the other player's selection stays.
    #[test]
    fn clear_selected_ends_a_pick_and_leaves_every_card_in_place() {
        let mut fx = Fx::new();
        fx.om(P0).hand = counts(&[(COPPER, 1), (ESTATE, 1)]);
        fx.om(P0).hand_seen = counts(&[(ESTATE, 1)]);
        fx.om(P1).hand = counts(&[(SILVER, 1)]);
        fx.z.select(Loc::Hand(P0), s(COPPER));
        fx.z.select(Loc::Hand(P1), s(SILVER));
        let unselected = |z: &Zones| {
            let mut v = Vec::new();
            z.kinds_in(Loc::Hand(P0), Slot::FIRST, &mut |k| v.push(k.index()));
            v
        };
        assert_eq!(unselected(&fx.z), [ESTATE]);
        let before = fx.z;
        fx.z.clear_selected(P0);
        assert_eq!(fx.z.selected(P0), &Counts::default());
        assert_eq!(unselected(&fx.z), [COPPER, ESTATE]);
        assert_eq!(fx.z.selected(P1), &counts(&[(SILVER, 1)]), "the other player's pick stays");
        assert_eq!((fx.o(P0).hand, fx.z.census()), (before.own[0].hand, before.census()));
        assert_eq!(fx.o(P0).hand_seen, counts(&[(ESTATE, 1)]), "the other player's marks stay");
    }

    // --- Deck rules -----------------------------------------------------------------------

    #[test]
    fn a_draw_takes_known_top_positions_in_order() {
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 3)], &[(ESTATE, owner_only()), (GOLD, Seen::NOBODY), (SILVER, Seen::BOTH)]);
        let drawn: Vec<_> = (0..4).map(|_| fx.apply(P0, Move::Draw).card).collect();
        assert_eq!(drawn, [Some(s(SILVER)), Some(s(GOLD)), Some(s(ESTATE)), Some(s(COPPER))]);
    }

    #[test]
    fn a_look_fixes_a_position_and_a_later_draw_returns_that_card() {
        for seed in 0..200 {
            let mut fx = Fx::new();
            fx.rng = Rng::new(seed);
            fx.deck(P0, &[(COPPER, 3), (SILVER, 3), (GOLD, 3), (ESTATE, 3)], &[]);
            fx.apply(P0, Move::Look(3));
            let looked: Vec<_> = (0..3).map(|i| fx.z.known_top(P0, i)).collect();
            assert!(looked.iter().all(Option::is_some));
            fx.apply(P1, Move::Draw);
            let drawn: Vec<_> = (0..3).map(|_| fx.apply(P0, Move::Draw).card).collect();
            assert_eq!(drawn, looked, "seed {seed}");
        }
    }

    /// For every verb that takes cards from a deck: a deck of 2 asked for 4 first fixes the 2,
    /// then the shuffled discard pile goes beneath, so the 2 old cards come first. The old cards
    /// are Gold and the discard pile is Copper, so the order shows whatever the draws.
    #[test]
    fn a_short_deck_fixes_what_is_left_and_puts_the_shuffled_cards_beneath() {
        type Take = fn(&mut Fx) -> Vec<Option<Slot>>;
        let verbs: [(&str, Take); 8] = [
            ("draw", |fx| (0..4).map(|_| fx.apply(P0, Move::Draw).card).collect()),
            ("reveal_top", |fx| (0..4).map(|_| fx.apply(P0, Move::RevealTop).card).collect()),
            ("top_to_hand", |fx| (0..4).map(|_| fx.apply(P0, Move::TopToHand).card).collect()),
            ("discard_from_deck", |fx| (0..4).map(|_| fx.apply(P0, Move::DiscardFromDeck(0)).card).collect()),
            ("trash_from_deck", |fx| (0..4).map(|_| fx.apply(P0, Move::TrashFromDeck(0)).card).collect()),
            ("look_top", |fx| {
                fx.apply(P0, Move::Look(4));
                (0..4).map(|i| fx.z.known_top(P0, i)).collect()
            }),
            ("reveal_in_place", |fx| {
                fx.apply(P0, Move::RevealInPlace(4));
                (0..4).map(|i| fx.cell(P0, i).map(|(k, _)| k)).collect()
            }),
            ("place_known", |fx| {
                fx.apply(P0, Move::Look(4));
                fx.apply(P0, Move::PlaceKnown(s(COPPER), 0, 4));
                (0..4).map(|i| fx.z.known_top(P0, i)).collect()
            }),
        ];
        for (name, take) in verbs {
            for seed in 0..20 {
                let mut fx = Fx::new();
                fx.rng = Rng::new(seed);
                fx.deck(P0, &[(GOLD, 2)], &[]);
                fx.om(P0).discard = counts(&[(COPPER, 5)]);
                fx.om(P0).discard_top = Some(s(COPPER));
                fx.apply(P0, Move::Shuffle);
                assert_eq!(fx.cell(P0, 0), Some((s(GOLD), Seen::NOBODY)), "{name}: fixed before the shuffle");
                assert_eq!(fx.cell(P0, 2), None, "{name}: shuffled beneath");
                let got = take(&mut fx);
                let expect =
                    if name == "place_known" { [COPPER, GOLD, GOLD, COPPER] } else { [GOLD, GOLD, COPPER, COPPER] };
                assert_eq!(got, expect.map(|k| Some(s(k))), "{name} seed {seed}");
            }
        }
    }

    #[test]
    fn a_reshuffle_clears_what_the_other_player_saw_of_the_discard_pile() {
        let mut fx = Fx::new();
        fx.deck(P0, &[], &[]);
        fx.apply(P0, Move::Gain(s(GOLD), GainTo::Discard));
        fx.apply(P0, Move::Gain(s(SILVER), GainTo::Discard));
        fx.om(P0).discard = fx.o(P0).discard.with(s(COPPER), 3);
        assert_eq!(fx.o(P0).discard_seen, counts(&[(GOLD, 1), (SILVER, 1)]));
        fx.apply(P0, Move::Shuffle);
        assert_eq!(fx.o(P0).discard_seen, Counts::default());
        assert_eq!(fx.o(P0).discard_top, None);
        assert!(fx.o(P0).deck.cells().iter().all(|c| c.card().is_none()), "no position is known to anyone");
        fx.apply(P0, Move::Draw);
        assert_eq!(fx.o(P0).hand_seen, Counts::default(), "a drawn Gold is not known to have been the Gold");
    }

    /// Positions past `len` return to `UNKNOWN`, so a deck that held two cards and a deck that
    /// held one compare equal when they hold the same positions now. Both drew a card both
    /// players had seen, so they agree on who saw the card drawn last (`Own::drawn_seen`).
    #[test]
    fn deck_positions_past_its_length_are_reset_so_equal_games_compare_equal() {
        let mut a = Fx::new();
        let mut b = Fx::new();
        a.apply(P0, Move::Gain(s(SILVER), GainTo::DeckTop));
        a.apply(P0, Move::Gain(s(GOLD), GainTo::DeckTop));
        a.apply(P0, Move::Draw);
        a.apply(P0, Move::DiscardFromDeck(0));
        b.apply(P0, Move::Gain(s(GOLD), GainTo::DeckTop));
        b.apply(P0, Move::Draw);
        b.apply(P0, Move::Gain(s(SILVER), GainTo::Discard));
        assert_eq!(a.z, b.z);
        a.apply(P1, Move::Gain(s(ESTATE), GainTo::DeckTop));
        a.apply(P1, Move::TrashFromDeck(0));
        b.apply(P1, Move::Trash(s(ESTATE), Loc::Supply));
        assert_eq!(a.z, b.z);
    }

    /// The lazy draw has the distribution of a shuffle. A deck of 3 Copper, 2 Silver and 1 Gold,
    /// all unknown, is drawn out 60,000 times from one fixed seed. For each position, and for
    /// each pair of kinds at positions 0 and 1, the count must be within 5 standard deviations
    /// of N p (binomial). Under a correct shuffle, each of the 18 + 9 counts leaves that band
    /// with probability about 5.7e-7, so the test raises a false alarm with probability below
    /// 27 * 5.7e-7 = 1.6e-5 (union bound). Deterministic: the seed is fixed.
    #[test]
    fn the_lazy_draw_has_the_distribution_of_a_shuffle() {
        const N: u32 = 60_000;
        let c = [3.0, 2.0, 1.0];
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 3), (SILVER, 2), (GOLD, 1)], &[]);
        let template = fx.z;
        let mut at = [[0u32; 3]; 6];
        let mut pair = [[0u32; 3]; 3];
        fx.rng = Rng::new(0x0dd_ba11);
        for _ in 0..N {
            fx.z = template;
            let order: Vec<usize> = (0..6).map(|_| fx.apply(P0, Move::Draw).card.expect("6 cards").index()).collect();
            for (i, &k) in order.iter().enumerate() {
                at[i][k] += 1;
            }
            pair[order[0]][order[1]] += 1;
        }
        let within = |count: u32, p: f64| {
            let sd = (N as f64 * p * (1.0 - p)).sqrt();
            (count as f64 - N as f64 * p).abs() <= 5.0 * sd
        };
        for (i, row) in at.iter().enumerate() {
            for k in 0..3 {
                assert!(within(row[k], c[k] / 6.0), "kind {k} at position {i}: {}", row[k]);
            }
        }
        for a in 0..3 {
            for b in 0..3 {
                let p = c[a] * (c[b] - if a == b { 1.0 } else { 0.0 }) / 30.0;
                assert!(within(pair[a][b], p), "kinds {a} then {b}: {}", pair[a][b]);
            }
        }
        assert_eq!(pair[GOLD][GOLD], 0);
    }

    /// The lazy draw keeps the distribution of a shuffle when looks, a top-deck and a reshuffle
    /// come between draws. An unknown deck of 3 Copper, 2 Silver and 1 Estate; a discard pile of
    /// 2 Gold, 1 Silver and 1 Estate; a hand of 1 Gold and 1 Estate. Look at 2, draw, top-deck the
    /// Gold, look at 3, draw twice, discard the Estate in public, draw twice, shuffle with 2 cards
    /// left, look at 4, draw 7. Each look must equal what the later draws return. A physical deck
    /// makes each of the 60 orders of the first 6 cards and the 30 of the 5 reshuffled ones
    /// equally likely, so each of the 1,800 outcomes (the 4 unknown cards drawn first, then the
    /// last 7 draws) has probability 1/1800. 360,000 trials from one fixed seed: every outcome
    /// occurs, no other does, and each count is within 5 standard deviations of 200. The exact
    /// binomial tail beyond that band is 1.1e-6, so a correct draw fails one of the 1,800 counts
    /// with probability below 2.0e-3 (union bound). A band of 6 let a 1 percent bias pass (second
    /// review of pull request 15).
    #[test]
    fn looks_a_topdeck_and_a_reshuffle_between_draws_keep_the_distribution_of_a_shuffle() {
        const N: u32 = 360_000;
        let mut fx = Fx::new();
        fx.deck(P0, &[(COPPER, 3), (SILVER, 2), (ESTATE, 1)], &[]);
        fx.om(P0).hand = counts(&[(GOLD, 1), (ESTATE, 1)]);
        fx.om(P0).discard = counts(&[(GOLD, 2), (SILVER, 1), (ESTATE, 1)]);
        fx.om(P0).discard_seen = counts(&[(GOLD, 1)]);
        fx.om(P0).discard_top = Some(s(GOLD));
        let template = fx.z;
        fx.rng = Rng::new(0xc0ffee);
        let draw = |fx: &mut Fx| fx.apply(P0, Move::Draw).card.expect("a card").index() as u8;
        let known = |fx: &Fx, i: u8| fx.z.known_top(P0, i).expect("looked at").index() as u8;
        let mut tally: BTreeMap<[u8; 11], u32> = BTreeMap::new();
        for _ in 0..N {
            fx.z = template;
            let mut out = [0u8; 11];
            fx.apply(P0, Move::Look(2));
            let looked = [known(&fx, 0), known(&fx, 1)];
            out[0] = draw(&mut fx);
            assert_eq!(out[0], looked[0]);
            fx.apply(P0, Move::Topdeck(s(GOLD)));
            fx.apply(P0, Move::Look(3));
            assert_eq!([known(&fx, 0), known(&fx, 1)], [GOLD as u8, looked[1]]);
            let third = known(&fx, 2);
            assert_eq!(draw(&mut fx), GOLD as u8);
            out[1] = draw(&mut fx);
            assert_eq!(out[1], looked[1]);
            assert_eq!(fx.apply(P0, Move::Discard(s(ESTATE), Loc::Hand(P0))).moved, 1);
            out[2] = draw(&mut fx);
            assert_eq!(out[2], third);
            out[3] = draw(&mut fx);
            assert_eq!(fx.z.size(Loc::Deck(P0)), 2);
            assert_eq!(fx.apply(P0, Move::Shuffle).moved, 5);
            fx.apply(P0, Move::Look(4));
            let four: Vec<u8> = (0..4).map(|i| known(&fx, i)).collect();
            for k in &mut out[4..] {
                *k = draw(&mut fx);
            }
            assert_eq!(out[4..8], four[..]);
            assert!(fx.z.deck_empty(P0));
            *tally.entry(out).or_insert(0) += 1;
        }
        assert_eq!(tally.len(), 1800, "every one of 60 * 30 outcomes occurs, and no other");
        let expect = N as f64 / 1800.0;
        let sd = (expect * (1.0 - 1.0 / 1800.0)).sqrt();
        let mut worst = 0.0f64;
        for (out, &n) in &tally {
            let dev = (n as f64 - expect).abs() / sd;
            worst = worst.max(dev);
            assert!(dev <= 5.0, "{out:?} drawn {n} times, expected {expect:.1}, sd {sd:.2}");
        }
        println!("mixed draws: 1800 outcomes over {N} trials, worst deviation {worst:.2} sd");
    }

    // --- Mats and cards that wait set aside ------------------------------------------------

    /// The Native Village mat: the other player sees its size and the cards it knew before they
    /// went there, and still knows those when the mat is taken into the hand; whoever controls
    /// the owner's turn sees a card go there, and a look shows the whole mat.
    #[test]
    fn the_village_mat_keeps_what_the_other_player_knew() {
        let mut fx = Fx::new();
        fx.apply(P0, Move::Draw);
        let (known, _) = fx.o(P0).hand.iter().next().expect("one card");
        fx.apply(P0, Move::RevealTopdeck(known));
        assert_eq!(fx.apply(P0, Move::TopToVillage), outcome(1, Some(known)));
        fx.apply(P0, Move::TopToVillage);
        let mat = fx.o(P0).village;
        assert_eq!((mat.total(), fx.o(P0).village_seen), (2, counts(&[(known.index(), 1)])));
        assert_eq!(fx.z.seen_by(P1, Loc::VillageMat(P0)), counts(&[(known.index(), 1)]));
        assert_eq!(fx.apply(P0, Move::VillageToHand), outcome(2, None));
        assert_eq!((fx.o(P0).hand, fx.o(P0).hand_seen), (mat, counts(&[(known.index(), 1)])));
        assert_eq!(fx.apply(P0, Move::VillageToHand), NOTHING, "an empty mat");
        fx.apply(P0, Move::TopToVillage);
        fx.z.apply(&fx.k, P0, P1, Move::TopToVillage, &mut fx.rng);
        assert_eq!(fx.o(P0).village_seen.total(), 1, "P1 controlled the second only");
        fx.z.apply(&fx.k, P0, P1, Move::LookMat(Loc::VillageMat(P0)), &mut fx.rng);
        assert_eq!(fx.o(P0).village_seen, fx.o(P0).village);
        assert_eq!(fx.z.violation(), None);
    }

    /// Cards that wait set aside: one value whatever order they went in, and counted as their
    /// owner's. A card the other player had seen is one they know when it comes back alone; of two
    /// cards they do not learn which comes back first.
    #[test]
    fn a_card_that_waits_set_aside_alone_comes_back_with_who_had_seen_it() {
        let hand = [s(COPPER), s(ESTATE)];
        let set = |order: [Slot; 2]| {
            let mut fx = Fx::new();
            for k in hand {
                fx.z.supply.counts.remove(k);
                fx.z.own[P0.index()].hand.add(k);
            }
            for k in order {
                assert_eq!(fx.apply(P0, Move::SetAsideDown(k, Loc::Waiting(Group::haven(P0)))), outcome(1, Some(k)));
            }
            fx
        };
        let mut fx = set(hand);
        assert_eq!(fx.z.waiting, set([hand[1], hand[0]]).z.waiting, "no order");
        let g = Group::haven(P0);
        assert_eq!((fx.z.size(Loc::Waiting(g)), fx.z.size(Loc::Waiting(Group::haven(P1)))), (2, 0));
        assert_eq!(fx.z.owned(P0).get(hand[0]), 1 + fx.o(P0).deck.contents().get(hand[0]));
        assert_eq!(fx.z.seen_by(P1, Loc::Waiting(g)).total(), 0);
        fx.z.apply(&fx.k, P0, P1, Move::LookWaiting(hand[1], g), &mut fx.rng);
        assert_eq!(fx.z.seen_by(P1, Loc::Waiting(g)), counts(&[(ESTATE, 1)]));
        assert_eq!(fx.apply(P0, Move::Return(s(GOLD), g)), NOTHING);
        assert_eq!(fx.z.seen_by(P1, Loc::Waiting(g)).total(), 1, "nothing left, so no mark is lost");
        for first in [0, 1] {
            let mut fx = Fx { z: fx.z, ..Fx::new() };
            assert_eq!(fx.apply(P0, Move::Return(hand[first], g)), outcome(1, Some(hand[first])));
            assert_eq!((fx.o(P0).hand_seen.total(), fx.z.seen_by(P1, Loc::Waiting(g)).total()), (0, 0));
            let last = hand[1 - first];
            fx.z.apply(&fx.k, P0, P1, Move::LookWaiting(last, g), &mut fx.rng);
            assert_eq!(fx.apply(P0, Move::Return(last, g)), outcome(1, Some(last)));
            assert_eq!(fx.o(P0).hand_seen, counts(&[(last.index(), 1)]));
            assert_eq!(fx.apply(P0, Move::Return(last, g)), NOTHING);
            assert_eq!(fx.z.violation(), None);
        }
    }

    /// Two copies of one kind and another card, all seen: whichever leaves, one copy stays proved.
    #[test]
    fn a_hidden_return_from_a_group_lowers_each_kind_by_one() {
        let g = Group::haven(P0);
        let left = [COPPER, ESTATE].map(|first| {
            let mut fx = Fx::new();
            for k in [COPPER, COPPER, ESTATE].map(s) {
                fx.z.supply.counts.remove(k);
                fx.z.own[P0.index()].hand.add(k);
                fx.z.apply(&fx.k, P0, P1, Move::SetAsideDown(k, Loc::Waiting(g)), &mut fx.rng);
            }
            assert_eq!(fx.z.seen_by(P1, Loc::Waiting(g)).total(), 3);
            assert_eq!(fx.apply(P0, Move::Return(s(first), g)), outcome(1, Some(s(first))));
            assert_eq!(fx.o(P0).hand_seen.total(), 0);
            assert_eq!(fx.z.violation(), None);
            fx.z.seen_by(P1, Loc::Waiting(g))
        });
        assert_eq!(left, [counts(&[(COPPER, 1)]); 2]);
    }

    // --- Conservation ---------------------------------------------------------------------

    /// Defines `VERBS`, and a `match` that stops the build when `Move` has a verb the list lacks.
    macro_rules! verbs {
        ($($verb:ident),*) => {
            /// Every verb of `Move`, plus `enter_play`, by name.
            const VERBS: &[&str] = &[$(stringify!($verb),)* "enter_play"];
            const _: fn(Move) = |m| match m {
                $(Move::$verb { .. })|* => (),
            };
        };
    }
    verbs!(
        Draw,
        Look,
        Reveal,
        RevealHand,
        RevealTop,
        RevealInPlace,
        TopToHand,
        ShownToHand,
        RevealDiscard,
        LookDiscard,
        Gain,
        Trash,
        Discard,
        Topdeck,
        RevealTopdeck,
        DiscardToDeck,
        DiscardToDeckShown,
        DiscardToHand,
        SetAside,
        AsideToHand,
        AsideToDeck,
        DiscardFromDeck,
        DiscardFromTop,
        TrashFromDeck,
        PlaceKnown,
        DiscardMany,
        TrashMany,
        DiscardAside,
        ShuffleAsideIntoDeck,
        ShuffleIntoDeck,
        PilesToHand,
        DeckToDiscard,
        LeavePlay,
        Shuffle,
        Cleanup,
        ReturnFromPlay,
        Inherit,
        ToMat,
        TopToVillage,
        VillageToHand,
        SetAsideDown,
        Return,
        StrandOne,
        LookMat,
        LookWaiting,
        ToTavern,
        TopToWaiting,
        SelectedToWaiting,
        ReturnGroup,
        StrandGroup,
        GainFromTrash,
        TakeMoved,
        RevealDiscarded
    );

    /// A random game in progress: the zones, the engine's chance source, the walk's own
    /// generator for choosing moves, and the handles of cards put into play.
    struct Walk {
        fx: Fx,
        pick: Rng,
        refs: Vec<PlayRef>,
        stale: Vec<PlayRef>,
    }

    impl Walk {
        fn new(seed: u64) -> Walk {
            let mut fx = Fx::new();
            fx.rng = Rng::new(seed ^ 0x9e37_79b9);
            Walk { fx, pick: Rng::new(seed), refs: Vec::new(), stale: Vec::new() }
        }

        fn below(&mut self, n: usize) -> usize {
            self.pick.below(n as u32) as usize
        }

        fn one_of<T: Copy>(&mut self, xs: &[T]) -> Option<T> {
            (!xs.is_empty()).then(|| xs[self.below(xs.len())])
        }

        /// Kinds a move from `at` can take one of. For `Loc::Deck`, the top position when known.
        fn present(&self, at: Loc) -> Vec<Slot> {
            if let Loc::Deck(p) = at {
                let d = &self.fx.o(p).deck;
                return d.at(0).and_then(|ix| d.cells[ix].card()).map(|(k, _)| k).into_iter().collect();
            }
            Slot::all().filter(|&k| self.fx.z.count(at, k) > 0).collect()
        }

        fn absent(&self, at: Loc) -> Vec<Slot> {
            let present = self.present(at);
            Slot::all().filter(|k| !present.contains(k)).collect()
        }

        fn zone(&mut self, p: Player) -> Loc {
            let zones = [
                Loc::Hand(p),
                Loc::Deck(p),
                Loc::Discard(p),
                Loc::InPlay(p),
                Loc::Tavern(p),
                Loc::IslandMat(p),
                Loc::VillageMat(p),
                Loc::Waiting(Group::haven(p)),
                Loc::Stranded(p),
                Loc::Aside(p),
                Loc::PossessedTrash(p),
                Loc::Supply,
            ];
            zones[self.below(zones.len())]
        }

        fn live(&mut self) -> Option<PlayRef> {
            let z = self.fx.z;
            self.refs.retain(|&r| z.find(r).is_some());
            self.one_of(&self.refs.clone())
        }

        /// Seen positions of `p`'s deck from position `at` down, by kind.
        fn seen_from(&self, p: Player, at: usize) -> Vec<Slot> {
            let d = &self.fx.o(p).deck;
            (0..d.len().saturating_sub(at))
                .filter_map(|i| d.cells[i].card())
                .filter(|(_, s)| s.by(p))
                .map(|(k, _)| k)
                .collect()
        }

        fn random_hosts(&mut self) -> HostSet {
            let mut hosts = HostSet::EMPTY;
            for &r in &self.refs.clone() {
                if self.below(3) == 0 {
                    hosts.insert(r.ix());
                }
            }
            hosts
        }

        /// Kinds of `p`'s cards in play that do not stay with `hosts`.
        fn leaving_kinds(&self, p: Player, hosts: HostSet) -> Vec<Slot> {
            let z = &self.fx.z;
            let mut leaving = z.play.settled[p.index()];
            for ix in z.play.live.minus(z.staying(hosts)).iter().filter(|&ix| z.play.cards[ix].owner == p) {
                leaving.add(z.play.cards[ix].card);
            }
            Slot::all().filter(|&k| leaving.get(k) > 0).collect()
        }

        /// A random legal move of verb `v` (its card is at its source), applied; `false` when
        /// the state offers none.
        fn legal(&mut self, v: usize) -> bool {
            let p = if self.below(2) == 0 { P0 } else { P1 };
            let controller = if self.below(10) == 0 { p.other() } else { p };
            let deck = self.fx.z.size(Loc::Deck(p)) as usize;
            let m = match VERBS[v] {
                "Draw" if deck > 0 => Move::Draw,
                "Look" if deck > 0 => Move::Look(1 + self.below(4) as u8),
                "Reveal" => match self.one_of(&self.present(Loc::Hand(p))) {
                    Some(k) => Move::Reveal(k),
                    None => return false,
                },
                "RevealHand" if self.fx.z.size(Loc::Hand(p)) > 0 => Move::RevealHand,
                "RevealTop" if deck > 0 => Move::RevealTop,
                "RevealInPlace" if deck > 0 => Move::RevealInPlace(1 + self.below(3) as u8),
                "TopToHand" if deck > 0 => Move::TopToHand,
                "ShownToHand" => {
                    let shown = shown_top(&self.fx.z, p);
                    let Some(k) = self.one_of(&shown) else { return false };
                    Move::ShownToHand(k, shown.len() as u8)
                }
                "RevealDiscard" if self.fx.z.size(Loc::Discard(p)) > 0 => Move::RevealDiscard,
                "LookDiscard" if self.fx.z.size(Loc::Discard(p)) > 0 => Move::LookDiscard,
                "Gain" => {
                    let to = [GainTo::Discard, GainTo::Hand, GainTo::DeckTop][self.below(3)];
                    match self.one_of(&self.present(Loc::Supply)) {
                        Some(k) => Move::Gain(k, to),
                        None => return false,
                    }
                }
                "Trash" | "Discard" => {
                    let from = self.zone(p);
                    let Some(k) = self.one_of(&self.present(from)) else { return false };
                    if VERBS[v] == "Trash" {
                        Move::Trash(k, from)
                    } else {
                        Move::Discard(k, from)
                    }
                }
                "Topdeck" | "RevealTopdeck" | "SetAside" | "ToMat" | "SetAsideDown" | "ToTavern" => {
                    let Some(k) = self.one_of(&self.present(Loc::Hand(p))) else { return false };
                    match VERBS[v] {
                        "ToMat" => Move::ToMat(k, Loc::IslandMat(p)),
                        "SetAsideDown" => Move::SetAsideDown(k, Loc::Waiting(Group::haven(p))),
                        "Topdeck" => Move::Topdeck(k),
                        "RevealTopdeck" => Move::RevealTopdeck(k),
                        "ToTavern" => Move::ToTavern(k),
                        _ => Move::SetAside(k),
                    }
                }
                "DiscardToDeck" | "DiscardToDeckShown" => {
                    let Some(k) = self.one_of(&self.present(Loc::Discard(p))) else { return false };
                    if VERBS[v] == "DiscardToDeck" {
                        Move::DiscardToDeck(k)
                    } else {
                        Move::DiscardToDeckShown(k, 1 + self.below(3) as u8)
                    }
                }
                "DiscardToHand" => match self.one_of(&self.present(Loc::Discard(p))) {
                    Some(k) => Move::DiscardToHand(k, self.below(2) == 1),
                    None => return false,
                },
                "GainFromTrash" => match self.one_of(&self.present(Loc::Trash)) {
                    Some(k) => Move::GainFromTrash(k, [GainTo::Discard, GainTo::Hand, GainTo::DeckTop][self.below(3)]),
                    None => return false,
                },
                "TakeMoved" => {
                    let from = [Loc::DiscardTop(p), Loc::Hand(p), Loc::Trash][self.below(3)];
                    let to = [Loc::Deck(p), Loc::Hand(p), Loc::Waiting(Group::haven(p))][self.below(3)];
                    let Some(k) = self.one_of(&self.present(from)) else { return false };
                    Move::TakeMoved(k, from, to)
                }
                "RevealDiscarded" => match self.one_of(&self.present(Loc::Discard(p))) {
                    Some(k) => Move::RevealDiscarded(k),
                    None => return false,
                },
                "AsideToHand" => match self.one_of(&self.present(Loc::Aside(p))) {
                    Some(k) => Move::AsideToHand(k),
                    None => return false,
                },
                "DiscardFromTop" if deck > 2 => Move::DiscardFromTop(1 + self.below(7) as u8),
                "AsideToDeck" => {
                    let Some(k) = self.one_of(&self.present(Loc::Aside(p))) else { return false };
                    Move::AsideToDeck(k, self.below(2) == 0)
                }
                "DiscardFromDeck" if deck > 0 => Move::DiscardFromDeck(self.below(deck.min(4)) as u8),
                "TrashFromDeck" if deck > 0 => Move::TrashFromDeck(self.below(deck.min(4)) as u8),
                "PlaceKnown" => {
                    let at = self.below(3);
                    let Some(k) = self.one_of(&self.seen_from(p, at)) else { return false };
                    Move::PlaceKnown(k, at as u8, u8::MAX)
                }
                "DiscardMany" | "TrashMany" => {
                    let from = if self.below(3) == 0 { Loc::DeckTop(p, 1 + self.below(4) as u8) } else { Loc::Hand(p) };
                    for _ in 0..1 + self.below(4) {
                        if let Some(k) = self.one_of(&self.present(from)) {
                            self.fx.z.select(from, k);
                        }
                    }
                    if self.fx.z.selected(p).total() == 0 {
                        return false;
                    }
                    if VERBS[v] == "DiscardMany" {
                        Move::DiscardMany(from)
                    } else {
                        Move::TrashMany(from)
                    }
                }
                "DiscardAside" => {
                    let aside = self.present(Loc::Aside(p));
                    let mask = if self.below(2) == 0 { u64::MAX } else { self.pick.next_u64() };
                    if !aside.iter().any(|k| mask >> k.index() & 1 != 0) {
                        return false;
                    }
                    Move::DiscardAside(mask)
                }
                "ShuffleAsideIntoDeck" if self.fx.z.size(Loc::Aside(p)) > 0 => Move::ShuffleAsideIntoDeck,
                "ShuffleIntoDeck" => {
                    let from = [Loc::Hand(p), Loc::Discard(p)][self.below(2)];
                    for _ in 0..self.below(4) {
                        if let Some(k) = self.one_of(&self.present(from)) {
                            self.fx.z.select(from, k);
                        }
                    }
                    if self.fx.z.selected(p).total() == self.fx.z.size(from) {
                        self.fx.z.clear_selected(p);
                        return false;
                    }
                    Move::ShuffleIntoDeck(from)
                }
                "PilesToHand" if deck > 0 || self.fx.z.size(Loc::Discard(p)) > 0 => Move::PilesToHand,
                "DeckToDiscard" if deck > 0 => Move::DeckToDiscard,
                "LeavePlay" => {
                    let Some(r) = self.live() else { return false };
                    let owner = self.fx.z.find(r).map_or(p, |c| c.owner);
                    let to = [Loc::Discard(owner), Loc::Tavern(owner), Loc::Supply, Loc::Trash, Loc::Hand(owner)]
                        [self.below(5)];
                    self.stale.push(r);
                    return self.run(owner, controller, Move::LeavePlay(r, to));
                }
                "TopToVillage" if deck > 0 => Move::TopToVillage,
                "VillageToHand" if self.fx.z.size(Loc::VillageMat(p)) > 0 => Move::VillageToHand,
                "LookMat" if self.fx.z.size(Loc::VillageMat(p)) > 0 => Move::LookMat(Loc::VillageMat(p)),
                "Return" | "StrandOne" | "LookWaiting" => {
                    let g = Group::haven(p);
                    let Some(k) = self.one_of(&self.present(Loc::Waiting(g))) else { return false };
                    match VERBS[v] {
                        "Return" => Move::Return(k, g),
                        "StrandOne" => Move::StrandOne(k, g),
                        _ => Move::LookWaiting(k, g),
                    }
                }
                "Shuffle" if self.fx.z.size(Loc::Discard(p)) > 0 => Move::Shuffle,
                "TopToWaiting" if deck > 0 => Move::TopToWaiting(Group::haven(p)),
                "SelectedToWaiting" => {
                    let from = if self.below(2) == 0 { Loc::Hand(p) } else { Loc::InPlay(p) };
                    for _ in 0..1 + self.below(3) {
                        if let Some(k) = self.one_of(&self.present(from)) {
                            self.fx.z.select(from, k);
                        }
                    }
                    if self.fx.z.selected(p).total() == 0 {
                        return false;
                    }
                    Move::SelectedToWaiting(from, HostSet::default(), Group::haven(p))
                }
                "ReturnGroup" if self.fx.z.size(Loc::Waiting(Group::haven(p))) > 0 => {
                    Move::ReturnGroup(Group::haven(p))
                }
                "StrandGroup" if self.fx.z.size(Loc::Waiting(Group::haven(p))) > 0 => {
                    Move::StrandGroup(Group::haven(p))
                }
                "Cleanup" => {
                    let hosts = self.random_hosts();
                    if self.fx.z.size(Loc::Hand(p)) == 0 && self.leaving_kinds(p, hosts).is_empty() {
                        return false;
                    }
                    Move::Cleanup(hosts)
                }
                "ReturnFromPlay" => {
                    let hosts = self.random_hosts();
                    let Some(k) = self.one_of(&self.leaving_kinds(p, hosts)) else { return false };
                    Move::ReturnFromPlay(hosts, k)
                }
                "Inherit" if !self.fx.z.kept_aside.is_full() => match self.one_of(&self.present(Loc::Supply)) {
                    Some(k) => Move::Inherit(k),
                    None => return false,
                },
                "enter_play" => {
                    let from =
                        [Loc::Hand(p), Loc::Discard(p), Loc::Tavern(p), Loc::Supply, Loc::Aside(p)][self.below(5)];
                    let Some(k) = self.one_of(&self.present(from)) else { return false };
                    let hosts = HostSet::from_bits(self.pick.next_u64() & self.pick.next_u64());
                    let fx = &mut self.fx;
                    let Some(r) = fx.z.enter_play(&fx.k, p, k, from, hosts, &mut fx.rng) else { return false };
                    if self.below(2) == 0 {
                        self.fx.z.set_busy(r, false);
                    }
                    if let Some(h) = self.live() {
                        if self.below(4) == 0 {
                            self.fx.z.keep(r, h);
                        }
                    }
                    self.refs.push(r);
                    return true;
                }
                _ => return false,
            };
            self.run(p, controller, m)
        }

        /// Applies a legal move, which must move or show at least one card.
        fn run(&mut self, p: Player, controller: Player, m: Move) -> bool {
            let fx = &mut self.fx;
            let o = fx.z.apply(&fx.k, p, controller, m, &mut fx.rng);
            assert!(o.moved > 0, "legal {m:?} did nothing");
            true
        }

        /// Tries a move of verb `v` whose card is not at its source, when the state allows one,
        /// and checks that it changes nothing, not even the chance source.
        fn gone(&mut self, v: usize) -> bool {
            let Some((p, m)) = self.gone_move(v) else { return false };
            let before = (self.fx.z, self.fx.rng);
            let fx = &mut self.fx;
            let o = match m {
                Gone::Move(m) => fx.z.apply(&fx.k, p, p, m, &mut fx.rng),
                Gone::EnterPlay(k, from) => {
                    assert_eq!(fx.z.enter_play(&fx.k, p, k, from, HostSet::EMPTY, &mut fx.rng), None);
                    NOTHING
                }
            };
            assert_eq!(o, NOTHING, "{m:?}");
            assert_eq!((self.fx.z, self.fx.rng), before, "{m:?} changed the game");
            true
        }

        fn gone_move(&mut self, v: usize) -> Option<(Player, Gone)> {
            let p = if self.below(2) == 0 { P0 } else { P1 };
            let z = self.fx.z;
            let deck = z.size(Loc::Deck(p)) as usize;
            let any = |w: &mut Walk, at: Loc| {
                let absent = w.absent(at);
                w.one_of(&absent)
            };
            let m = match VERBS[v] {
                "Draw" if deck == 0 => Move::Draw,
                "Look" if deck == 0 => Move::Look(1 + self.below(4) as u8),
                "RevealTop" if deck == 0 => Move::RevealTop,
                "RevealInPlace" if deck == 0 => Move::RevealInPlace(2),
                "TopToHand" if deck == 0 => Move::TopToHand,
                "ShownToHand" => {
                    let shown = shown_top(&self.fx.z, p);
                    let k = self.one_of(&Slot::all().filter(|k| !shown.contains(k)).collect::<Vec<_>>())?;
                    Move::ShownToHand(k, shown.len() as u8)
                }
                "ShuffleIntoDeck" => Move::ShuffleIntoDeck(Loc::Trash),
                "PilesToHand" if deck == 0 && z.size(Loc::Discard(p)) == 0 => Move::PilesToHand,
                "DeckToDiscard" if deck == 0 => Move::DeckToDiscard,
                "DiscardFromDeck" => Move::DiscardFromDeck((deck + self.below(3)) as u8),
                "TrashFromDeck" => Move::TrashFromDeck((deck + self.below(3)) as u8),
                "Reveal" => Move::Reveal(any(self, Loc::Hand(p))?),
                "Topdeck" => Move::Topdeck(any(self, Loc::Hand(p))?),
                "RevealTopdeck" => Move::RevealTopdeck(any(self, Loc::Hand(p))?),
                "SetAside" => Move::SetAside(any(self, Loc::Hand(p))?),
                "AsideToHand" => Move::AsideToHand(any(self, Loc::Aside(p))?),
                "DiscardFromTop" if deck == 0 => Move::DiscardFromTop(1 + self.below(7) as u8),
                "ToMat" => Move::ToMat(any(self, Loc::Hand(p))?, Loc::IslandMat(p)),
                "AsideToDeck" => Move::AsideToDeck(any(self, Loc::Aside(p))?, false),
                "SetAsideDown" => Move::SetAsideDown(any(self, Loc::Hand(p))?, Loc::Waiting(Group::haven(p))),
                "TopToVillage" if deck == 0 => Move::TopToVillage,
                "VillageToHand" if z.size(Loc::VillageMat(p)) == 0 => Move::VillageToHand,
                "LookMat" if z.size(Loc::VillageMat(p)) == 0 => Move::LookMat(Loc::VillageMat(p)),
                "Return" => Move::Return(any(self, Loc::Waiting(Group::haven(p)))?, Group::haven(p)),
                "StrandOne" => Move::StrandOne(any(self, Loc::Waiting(Group::haven(p)))?, Group::haven(p)),
                "LookWaiting" => Move::LookWaiting(any(self, Loc::Waiting(Group::haven(p)))?, Group::haven(p)),
                "ToTavern" => Move::ToTavern(any(self, Loc::Hand(p))?),
                "RevealHand" if z.size(Loc::Hand(p)) == 0 => Move::RevealHand,
                "RevealDiscard" if z.size(Loc::Discard(p)) == 0 => Move::RevealDiscard,
                "LookDiscard" if z.size(Loc::Discard(p)) == 0 => Move::LookDiscard,
                "Shuffle" if z.size(Loc::Discard(p)) == 0 => Move::Shuffle,
                "TopToWaiting" if deck == 0 => Move::TopToWaiting(Group::haven(p)),
                "SelectedToWaiting" => Move::SelectedToWaiting(Loc::Hand(p), HostSet::default(), Group::haven(p)),
                "ReturnGroup" if z.size(Loc::Waiting(Group::haven(p))) == 0 => Move::ReturnGroup(Group::haven(p)),
                "StrandGroup" if z.size(Loc::Waiting(Group::haven(p))) == 0 => Move::StrandGroup(Group::haven(p)),
                "Gain" => {
                    Move::Gain(any(self, Loc::Supply)?, [GainTo::Discard, GainTo::Hand, GainTo::DeckTop][self.below(3)])
                }
                "Inherit" => Move::Inherit(any(self, Loc::Supply)?),
                "GainFromTrash" => Move::GainFromTrash(any(self, Loc::Trash)?, GainTo::Hand),
                "TakeMoved" => Move::TakeMoved(any(self, Loc::Discard(p))?, Loc::DiscardTop(p), Loc::Deck(p)),
                "RevealDiscarded" => Move::RevealDiscarded(any(self, Loc::Discard(p))?),
                "Trash" | "Discard" => {
                    let from = self.zone(p);
                    let k = any(self, from)?;
                    if VERBS[v] == "Trash" {
                        Move::Trash(k, from)
                    } else {
                        Move::Discard(k, from)
                    }
                }
                "DiscardToDeck" => Move::DiscardToDeck(any(self, Loc::Discard(p))?),
                "DiscardToDeckShown" => Move::DiscardToDeckShown(any(self, Loc::Discard(p))?, 1),
                "DiscardToHand" => {
                    let k = any(self, Loc::Discard(p))?;
                    Move::DiscardToHand(k, self.below(2) == 1)
                }
                "PlaceKnown" => {
                    let at = self.below(3);
                    let seen = self.seen_from(p, at);
                    let k = self.one_of(&Slot::all().filter(|k| !seen.contains(k)).collect::<Vec<_>>())?;
                    Move::PlaceKnown(k, at as u8, u8::MAX)
                }
                "DiscardMany" => Move::DiscardMany(Loc::Hand(p)),
                "TrashMany" => Move::TrashMany(Loc::DeckTop(p, 3)),
                "DiscardAside" => {
                    let aside: u64 = self.present(Loc::Aside(p)).iter().map(|k| 1u64 << k.index()).sum();
                    Move::DiscardAside(self.pick.next_u64() & !aside)
                }
                "ShuffleAsideIntoDeck"
                    if z.size(Loc::Aside(p)) == 0 && z.own[p.index()].deck.pool.total() as usize == deck =>
                {
                    Move::ShuffleAsideIntoDeck
                }
                "LeavePlay" => {
                    let stale: Vec<PlayRef> = self.stale.iter().copied().filter(|&r| z.find(r).is_none()).collect();
                    let r = self.one_of(&stale)?;
                    Move::LeavePlay(r, [Loc::Discard(p), Loc::Trash, Loc::Supply][self.below(3)])
                }
                "Cleanup" if z.size(Loc::Hand(p)) + z.size(Loc::InPlay(p)) == 0 => {
                    Move::Cleanup(HostSet::from_bits(u64::MAX))
                }
                "ReturnFromPlay" => {
                    let hosts = HostSet::from_bits(self.pick.next_u64());
                    let leaving = self.leaving_kinds(p, hosts);
                    let k = self.one_of(&Slot::all().filter(|k| !leaving.contains(k)).collect::<Vec<_>>())?;
                    Move::ReturnFromPlay(hosts, k)
                }
                "enter_play" => {
                    let from =
                        [Loc::Hand(p), Loc::Discard(p), Loc::Tavern(p), Loc::Supply, Loc::Aside(p)][self.below(5)];
                    return Some((p, Gone::EnterPlay(any(self, from)?, from)));
                }
                _ => return None,
            };
            Some((p, Gone::Move(m)))
        }
    }

    /// The cards on top of `p`'s deck that both players have seen, up to four, the top first.
    fn shown_top(z: &Zones, p: Player) -> Vec<Slot> {
        let shown = |c: &Cell| c.card().filter(|&(_, seen)| seen == Seen::BOTH).map(|(k, _)| k);
        z.own[p.index()].deck.cells().iter().rev().map_while(shown).take(4).collect()
    }

    #[derive(Debug)]
    enum Gone {
        Move(Move),
        EnterPlay(Slot, Loc),
    }

    /// What every state must satisfy besides the census: marks never exceed the cards they
    /// mark, the deck's unknown positions match its pool, positions past its length are reset
    /// and the length is within the cap, and the discard pile has a top exactly when it has
    /// cards, one it holds.
    fn check_any(z: &Zones) {
        for o in &z.own {
            for (k, n) in o.hand_seen.iter() {
                assert!(n <= o.hand.get(k), "hand marks {k:?}");
            }
            for (k, n) in o.discard_seen.iter() {
                assert!(n <= o.discard.get(k), "discard marks {k:?}");
            }
            for (k, n) in o.village_seen.iter() {
                assert!(n <= o.village.get(k), "Native Village marks {k:?}");
            }
            for (k, n) in o.stranded_seen.iter() {
                assert!(n <= o.stranded.get(k), "marks {k:?} on the cards nothing brings back");
            }
            let unknown = o.deck.cells().iter().filter(|c| c.card().is_none()).count();
            assert_eq!(unknown, o.deck.pool.total() as usize, "unknown positions match the pool");
            assert!(o.deck.len() <= DECK_CAP);
            assert!(o.deck.cells[o.deck.len()..].iter().all(|&c| c == Cell::UNKNOWN), "reset past the length");
            assert_eq!(o.discard_top.is_some(), o.discard.total() > 0, "a top exactly when there are cards");
            assert!(o.discard_top.is_none_or(|t| o.discard.get(t) > 0));
        }
    }

    /// `check_any`, and no selection outlives the bulk move that takes it.
    fn check(z: &Zones) {
        check_any(z);
        for o in &z.own {
            assert_eq!(o.selected, Counts::default(), "no selection outlives its bulk move");
        }
    }

    /// Acceptance 3. 1,000 seeds, 150 legal moves each, every verb of `Move` and `enter_play`;
    /// after every move the census equals the setup totals.
    #[test]
    fn random_legal_moves_conserve_every_card() {
        let mut per_verb = [0u32; VERBS.len()];
        let mut moves = 0u32;
        for seed in 0..1200 {
            let mut w = Walk::new(seed);
            let totals = w.fx.z.census();
            assert_eq!(totals.total(), 305);
            let mut done = 0;
            while done < 160 {
                // One verb twice as often: it needs a card of its kind leaving play.
                let v = match w.below(VERBS.len() + 1) {
                    n if n == VERBS.len() => VERBS.iter().position(|&v| v == "ReturnFromPlay").expect("listed"),
                    n => n,
                };
                if !w.legal(v) {
                    continue;
                }
                done += 1;
                per_verb[v] += 1;
                assert_eq!(w.fx.z.census(), totals, "seed {seed} after {} ({done})", VERBS[v]);
                check(&w.fx.z);
            }
            moves += done;
        }
        println!("conservation: {moves} legal moves over 1200 seeds");
        for (name, n) in VERBS.iter().zip(per_verb) {
            println!("  {name}: {n}");
            assert!(n >= 1000, "{name} ran {n} times");
        }
        assert!(moves >= 100_000);
    }

    /// Acceptance 3, second half: a move whose card is not at its source changes nothing, not
    /// even the chance source, and reports nothing moved. A legal move between attempts keeps
    /// the game going.
    #[test]
    fn moves_whose_card_is_gone_change_nothing() {
        let mut per_verb = [0u32; VERBS.len()];
        for seed in 0..1000 {
            let mut w = Walk::new(seed);
            for _ in 0..90 {
                let v = w.below(VERBS.len());
                if w.gone(v) {
                    per_verb[v] += 1;
                }
                let v = w.below(VERBS.len());
                w.legal(v);
            }
        }
        let tried: u32 = per_verb.iter().sum();
        println!("moves whose card is gone: {tried}");
        for (name, n) in VERBS.iter().zip(per_verb) {
            println!("  {name}: {n}");
            assert!(n >= 100, "{name} tried {n} times");
        }
    }

    /// A second way of choosing moves, unlike `Walk`: games of 3 to 6 kinds with tiny decks, any
    /// verb with any argument (legal or not, any zone of either player, a random controller and
    /// random hosts), random selections and entries into play between moves, runs of one verb,
    /// and the rarer verbs weighted up.
    struct Anything {
        fx: Fx,
        pick: Rng,
        refs: Vec<PlayRef>,
        n_kinds: usize,
    }

    impl Anything {
        fn new(seed: u64) -> Anything {
            let mut pick = Rng::new(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x55);
            let n_kinds = 3 + pick.below(4) as usize;
            let mut supply = Counts::default();
            let mut decks = [Counts::default(); Player::COUNT];
            for k in 0..n_kinds {
                supply = supply.with(s(k), pick.below(6) as u8);
                for d in &mut decks {
                    *d = d.with(s(k), pick.below(3) as u8);
                }
            }
            let z = Zones::new(supply, decks).expect("a small game");
            Anything { fx: Fx { z, k: kinds(), rng: Rng::new(seed ^ 0xab_cdef) }, pick, refs: Vec::new(), n_kinds }
        }

        fn below(&mut self, n: usize) -> usize {
            self.pick.below(n as u32) as usize
        }

        fn player(&mut self) -> Player {
            if self.below(2) == 0 {
                P0
            } else {
                P1
            }
        }

        fn kind(&mut self) -> Slot {
            s(self.below(self.n_kinds))
        }

        fn loc(&mut self) -> Loc {
            let q = self.player();
            let n = self.below(6) as u8;
            let at = [
                Loc::Hand(q),
                Loc::Deck(q),
                Loc::DeckTop(q, n),
                Loc::Discard(q),
                Loc::DiscardTop(q),
                Loc::InPlay(q),
                Loc::Tavern(q),
                Loc::IslandMat(q),
                Loc::VillageMat(q),
                Loc::Waiting(Group::haven(q)),
                Loc::Stranded(q),
                Loc::Aside(q),
                Loc::PossessedTrash(q),
                Loc::Supply,
                Loc::Trash,
            ];
            at[self.below(at.len())]
        }

        /// A kind present at `at` three times in four, otherwise any kind of the game.
        fn near(&mut self, at: Loc) -> Slot {
            let present: Vec<Slot> = Slot::all().filter(|&k| self.fx.z.count(at, k) > 0).collect();
            if present.is_empty() || self.below(4) == 0 {
                self.kind()
            } else {
                present[self.below(present.len())]
            }
        }

        /// A handle from the ones handed out, stale or live.
        fn handle(&mut self) -> Option<PlayRef> {
            if self.refs.is_empty() || self.below(8) == 0 {
                return self.refs.last().copied();
            }
            let i = self.below(self.refs.len());
            Some(self.refs[i])
        }

        fn any_move(&mut self, verb: &str, p: Player) -> Option<Move> {
            let at = self.loc();
            let card = match verb {
                "Reveal" | "Topdeck" | "RevealTopdeck" | "SetAside" | "ToMat" | "SetAsideDown" | "ToTavern" => {
                    self.near(Loc::Hand(p))
                }
                "Return" | "StrandOne" | "LookWaiting" => self.near(Loc::Waiting(Group::haven(p))),
                "AsideToDeck" => self.near(Loc::Aside(p)),
                "DiscardToDeck" | "DiscardToDeckShown" | "DiscardToHand" => self.near(Loc::Discard(p)),
                "Gain" | "Inherit" => self.near(Loc::Supply),
                "AsideToHand" => self.near(Loc::Aside(p)),
                "Trash" | "Discard" => self.near(at),
                "ReturnFromPlay" => self.near(Loc::InPlay(p)),
                _ => self.kind(),
            };
            let n = 1 + self.below(5) as u8;
            let to = [GainTo::Discard, GainTo::Hand, GainTo::DeckTop][self.below(3)];
            Some(match verb {
                "Draw" => Move::Draw,
                "Look" => Move::Look(n),
                "Reveal" => Move::Reveal(card),
                "RevealHand" => Move::RevealHand,
                "RevealTop" => Move::RevealTop,
                "RevealInPlace" => Move::RevealInPlace(n),
                "TopToHand" => Move::TopToHand,
                "ShownToHand" => Move::ShownToHand(card, n),
                "RevealDiscard" => Move::RevealDiscard,
                "LookDiscard" => Move::LookDiscard,
                "Gain" => Move::Gain(card, to),
                "GainFromTrash" => Move::GainFromTrash(card, to),
                "TakeMoved" => Move::TakeMoved(card, at, Loc::Deck(p)),
                "RevealDiscarded" => Move::RevealDiscarded(card),
                "Trash" => Move::Trash(card, at),
                "Discard" => Move::Discard(card, at),
                "Topdeck" => Move::Topdeck(card),
                "RevealTopdeck" => Move::RevealTopdeck(card),
                "DiscardToDeck" => Move::DiscardToDeck(card),
                "DiscardToDeckShown" => Move::DiscardToDeckShown(card, n),
                "DiscardToHand" => Move::DiscardToHand(card, n % 2 == 1),
                "SetAside" => Move::SetAside(card),
                "ToTavern" => Move::ToTavern(card),
                "AsideToHand" => Move::AsideToHand(card),
                "DiscardFromTop" => Move::DiscardFromTop(self.below(16) as u8),
                "AsideToDeck" => Move::AsideToDeck(card, n % 2 == 0),
                "DiscardFromDeck" => Move::DiscardFromDeck(self.below(7) as u8),
                "TrashFromDeck" => Move::TrashFromDeck(self.below(7) as u8),
                "PlaceKnown" => Move::PlaceKnown(card, self.below(5) as u8, self.below(6) as u8),
                "DiscardMany" => Move::DiscardMany(at),
                "TrashMany" => Move::TrashMany(at),
                "DiscardAside" => Move::DiscardAside(self.pick.next_u64()),
                "ShuffleAsideIntoDeck" => Move::ShuffleAsideIntoDeck,
                "ShuffleIntoDeck" => Move::ShuffleIntoDeck(at),
                "PilesToHand" => Move::PilesToHand,
                "DeckToDiscard" => Move::DeckToDiscard,
                "LeavePlay" => Move::LeavePlay(self.handle()?, at),
                "Shuffle" => Move::Shuffle,
                "Cleanup" => Move::Cleanup(HostSet::from_bits(self.pick.next_u64() & self.pick.next_u64())),
                "ReturnFromPlay" => {
                    Move::ReturnFromPlay(HostSet::from_bits(self.pick.next_u64() & self.pick.next_u64()), card)
                }
                "Inherit" => Move::Inherit(card),
                "ToMat" => Move::ToMat(card, Loc::IslandMat(p)),
                "TopToVillage" => Move::TopToVillage,
                "VillageToHand" => Move::VillageToHand,
                "SetAsideDown" => Move::SetAsideDown(card, Loc::Waiting(Group::haven(p))),
                "Return" => Move::Return(card, Group::haven(p)),
                "StrandOne" => Move::StrandOne(card, Group::haven(p)),
                "LookMat" => Move::LookMat(Loc::VillageMat(p)),
                "LookWaiting" => Move::LookWaiting(card, Group::haven(p)),
                "TopToWaiting" => Move::TopToWaiting(Group::haven(p)),
                "SelectedToWaiting" => Move::SelectedToWaiting(at, HostSet::default(), Group::haven(p)),
                "ReturnGroup" => Move::ReturnGroup(Group::haven(p)),
                "StrandGroup" => Move::StrandGroup(Group::haven(p)),
                "enter_play" => return None,
                _ => unreachable!("no move for {verb}"),
            })
        }
    }

    /// Conservation under `Anything`: 4,000 seeds, 160 steps each; the census and `check_any`
    /// after every move. Bulk moves over `Loc::Deck` are included and refused.
    #[test]
    fn conservation_holds_under_any_verb_with_any_argument() {
        const RARE: [&str; 10] = [
            "DiscardAside",
            "ShuffleAsideIntoDeck",
            "DeckToDiscard",
            "LeavePlay",
            "Shuffle",
            "Cleanup",
            "Inherit",
            "PlaceKnown",
            "RevealInPlace",
            "ReturnFromPlay",
        ];
        let (mut moves, mut moved) = (0u32, 0u32);
        for seed in 0..4000 {
            let mut w = Anything::new(seed);
            let totals = w.fx.z.census();
            let mut verb = VERBS[w.below(VERBS.len())];
            for step in 0..160 {
                match w.below(10) {
                    0 | 1 => verb = RARE[w.below(RARE.len())],
                    2 | 3 => verb = VERBS[w.below(VERBS.len())],
                    _ => {}
                }
                if w.below(6) == 0 {
                    let (at, k) = (w.loc(), w.kind());
                    w.fx.z.select(at, k);
                }
                if w.below(9) == 0 {
                    let (p, from, k) = (w.player(), w.loc(), w.kind());
                    let hosts = HostSet::from_bits(w.pick.next_u64() & w.pick.next_u64());
                    let idle = w.below(2) == 0;
                    let fx = &mut w.fx;
                    if let Some(r) = fx.z.enter_play(&fx.k, p, k, from, hosts, &mut fx.rng) {
                        fx.z.set_busy(r, !idle);
                        w.refs.push(r);
                    }
                }
                let p = w.player();
                let Some(m) = w.any_move(verb, p) else { continue };
                let controller = if w.below(8) == 0 { p.other() } else { p };
                let fx = &mut w.fx;
                let o = fx.z.apply(&fx.k, p, controller, m, &mut fx.rng);
                moves += 1;
                moved += u32::from(o.moved > 0);
                assert_eq!(
                    fx.z.census(),
                    totals,
                    "seed {seed} step {step}: {m:?} by {p:?}, controlled by {controller:?}"
                );
                check_any(&fx.z);
            }
        }
        println!("any verb, any argument: {moves} moves applied, {moved} moved or showed a card");
        assert!(moves >= 200_000);
    }

    // --- What the other player can tell ---------------------------------------------------

    /// What P1 can observe of P0's side and the shared zones: P0's hand and discard pile sizes,
    /// the deck positions P1 has seen (the length included), the open zones, and the top of
    /// P0's discard pile.
    #[derive(PartialEq, Debug)]
    struct Visible {
        hand: u16,
        discard: u16,
        deck: Vec<Option<Slot>>,
        play: Counts,
        tavern: Counts,
        aside: Counts,
        possessed_trash: Counts,
        trash: Counts,
        supply: Counts,
        top: Option<Slot>,
        kept: Vec<(Slot, Option<Player>)>,
        island: Counts,
        village: u16,
        stranded: u16,
        waiting: Vec<Option<Slot>>,
    }

    fn visible_to_p1(z: &Zones) -> Visible {
        let o = &z.own[P0.index()];
        let mut waiting: Vec<_> = z.waiting_in(Group::haven(P0)).map(|(k, s)| s.by(P1).then_some(k)).collect();
        waiting.sort_unstable();
        Visible {
            hand: o.hand.total(),
            discard: o.discard.total(),
            deck: o.deck.cells().iter().map(|c| c.card().filter(|(_, s)| s.by(P1)).map(|(k, _)| k)).collect(),
            play: z.in_play(P0),
            tavern: o.tavern,
            aside: o.aside,
            possessed_trash: o.possessed_trash,
            trash: z.trash,
            supply: z.supply.counts,
            top: o.discard_top,
            kept: z.kept_aside.as_slice().iter().map(|a| (a.card, a.owner)).collect(),
            island: o.island,
            village: o.village.total(),
            stranded: o.stranded.total(),
            waiting,
        }
    }

    /// The verbs the two-world test plays for P0. `DiscardManyFromTop` is `DiscardMany` over the
    /// top 3 deck positions.
    const TWO_WORLD_VERBS: [&str; 47] = [
        "StrandOne",
        "TopToWaiting",
        "SelectAside",
        "ReturnGroup",
        "StrandGroup",
        "Draw",
        "Look",
        "Reveal",
        "RevealHand",
        "RevealTop",
        "RevealInPlace",
        "TopToHand",
        "ShownToHand",
        "RevealDiscard",
        "Gain",
        "Trash",
        "Discard",
        "Topdeck",
        "RevealTopdeck",
        "DiscardToDeck",
        "DiscardToDeckShown",
        "DiscardToHand",
        "SetAside",
        "AsideToHand",
        "DiscardFromTop",
        "DiscardFromDeck",
        "TrashFromDeck",
        "PlaceKnown",
        "DiscardMany",
        "DiscardManyFromTop",
        "DiscardAside",
        "ShuffleAsideIntoDeck",
        "ShuffleHandIn",
        "ShuffleDiscardIn",
        "PilesToHand",
        "DeckToDiscard",
        "Shuffle",
        "Cleanup",
        "ToMat",
        "TopToVillage",
        "VillageToHand",
        "SetAsideDown",
        "Return",
        "Strand",
        "ToTavern",
        "TakeMoved",
        "RevealDiscarded",
    ];

    /// Verbs that show the card they move: both worlds must make the same move, and a different
    /// card tells the worlds apart.
    const SHOWS_ITS_CARD: [&str; 20] = [
        "TakeMoved",
        "RevealDiscarded",
        "Reveal",
        "RevealTop",
        "RevealInPlace",
        "TopToHand",
        "ShownToHand",
        "Gain",
        "Trash",
        "Discard",
        "RevealTopdeck",
        "DiscardToDeckShown",
        "DiscardToHand",
        "SetAside",
        "AsideToHand",
        "DiscardFromTop",
        "DiscardFromDeck",
        "TrashFromDeck",
        "ToMat",
        "ToTavern",
    ];

    /// One of two games with the same public history and different hidden cards.
    struct World {
        fx: Fx,
        pick: Rng,
    }

    impl World {
        fn new(seed: u64, k: KindTable) -> World {
            let supply = counts(&[(COPPER, 20), (SILVER, 20), (GOLD, 20), (ESTATE, 9), (4, 9), (5, 9)]);
            let deck = counts(&[(COPPER, 7), (SILVER, 5)]);
            let z = Zones::new(supply, [deck, deck]).expect("170 cards fit");
            World { fx: Fx { z, k, rng: Rng::new(seed) }, pick: Rng::new(seed ^ 0x77) }
        }

        fn one_in(&mut self, at: Loc) -> Option<Slot> {
            let present: Vec<Slot> = Slot::all().filter(|&k| self.fx.z.count(at, k) > 0).collect();
            (!present.is_empty()).then(|| present[self.pick.below(present.len() as u32) as usize])
        }

        /// Selects `want` cards at `at`, at random, if it can.
        fn select_some(&mut self, at: Loc, want: u16) {
            for _ in 0..50 {
                if self.fx.z.selected(P0).total() >= want {
                    return;
                }
                if let Some(k) = self.one_in(at) {
                    self.fx.z.select(at, k);
                }
            }
        }

        /// A move of `verb` for P0. `lead` is the other world's move when the verb shows its card.
        fn two_world_move(&mut self, verb: &str, lead: Option<Move>, (n, at, to): (u8, usize, usize)) -> Option<Move> {
            if let Some(m) = lead {
                return Some(m);
            }
            let hand = Loc::Hand(P0);
            let deck = self.fx.z.size(Loc::Deck(P0)) as usize;
            let from_deck = (at % deck.max(1)).min(3) as u8;
            Some(match verb {
                "Draw" => Move::Draw,
                "Look" => Move::Look(n),
                "Reveal" => Move::Reveal(self.one_in(hand)?),
                "RevealHand" => Move::RevealHand,
                "RevealTop" => Move::RevealTop,
                "RevealInPlace" => Move::RevealInPlace(n),
                "TopToHand" => Move::TopToHand,
                "ShownToHand" => {
                    let shown = shown_top(&self.fx.z, P0);
                    let k = *shown.get(self.pick.below(shown.len().max(1) as u32) as usize)?;
                    Move::ShownToHand(k, shown.len() as u8)
                }
                "RevealDiscard" => Move::RevealDiscard,
                "Gain" => Move::Gain(self.one_in(Loc::Supply)?, [GainTo::Discard, GainTo::Hand, GainTo::DeckTop][to]),
                "Trash" => Move::Trash(self.one_in(hand)?, hand),
                "Discard" => Move::Discard(self.one_in(hand)?, hand),
                "Topdeck" => Move::Topdeck(self.one_in(hand)?),
                "RevealTopdeck" => Move::RevealTopdeck(self.one_in(hand)?),
                "DiscardToDeck" => Move::DiscardToDeck(self.one_in(Loc::Discard(P0))?),
                "DiscardToDeckShown" => Move::DiscardToDeckShown(self.one_in(Loc::Discard(P0))?, 1),
                "DiscardToHand" => Move::DiscardToHand(self.one_in(Loc::Discard(P0))?, to % 2 == 0),
                "TakeMoved" => {
                    let from = [hand, Loc::DiscardTop(P0)][at % 2];
                    Move::TakeMoved(self.one_in(from)?, from, Loc::Deck(P0))
                }
                "RevealDiscarded" => Move::RevealDiscarded(self.one_in(Loc::Discard(P0))?),
                "SetAside" => Move::SetAside(self.one_in(hand)?),
                "ToTavern" => Move::ToTavern(self.one_in(hand)?),
                "AsideToHand" => Move::AsideToHand(self.one_in(Loc::Aside(P0))?),
                "DiscardFromTop" => Move::DiscardFromTop(1 + (at % 7) as u8),
                "DiscardFromDeck" => Move::DiscardFromDeck(from_deck),
                "TrashFromDeck" => Move::TrashFromDeck(from_deck),
                "PlaceKnown" => {
                    let a = at % 3;
                    let end = a + 1 + usize::from(n);
                    let d = &self.fx.o(P0).deck;
                    let seen: Vec<Slot> = (d.len().saturating_sub(end)..d.len().saturating_sub(a))
                        .filter_map(|i| d.cells[i].card())
                        .filter(|(_, s)| s.by(P0))
                        .map(|(k, _)| k)
                        .collect();
                    let k = *seen.get(self.pick.below(seen.len() as u32) as usize)?;
                    Move::PlaceKnown(k, a as u8, end as u8)
                }
                "DiscardMany" => {
                    let total = self.fx.z.size(hand);
                    if total == 0 {
                        return None;
                    }
                    self.select_some(hand, 1 + u16::from(n) % total.min(4));
                    Move::DiscardMany(hand)
                }
                "DiscardManyFromTop" => {
                    let known = (0..3).filter(|&i| self.fx.z.known_top(P0, i).is_some()).count() as u16;
                    if known == 0 {
                        return None;
                    }
                    let window = Loc::DeckTop(P0, 3);
                    self.select_some(window, 1 + u16::from(n) % known.min(2));
                    Move::DiscardMany(window)
                }
                "DiscardAside" => Move::DiscardAside(u64::MAX),
                "ShuffleAsideIntoDeck" => Move::ShuffleAsideIntoDeck,
                "ShuffleHandIn" | "ShuffleDiscardIn" => {
                    let from = if verb == "ShuffleHandIn" { hand } else { Loc::Discard(P0) };
                    let total = self.fx.z.size(from);
                    if total == 0 {
                        return None;
                    }
                    self.select_some(from, u16::from(n) % total);
                    Move::ShuffleIntoDeck(from)
                }
                "PilesToHand" => Move::PilesToHand,
                "DeckToDiscard" => Move::DeckToDiscard,
                "Shuffle" => Move::Shuffle,
                "Cleanup" => Move::Cleanup(HostSet::EMPTY),
                "ToMat" => Move::ToMat(self.one_in(hand)?, Loc::IslandMat(P0)),
                "TopToVillage" => Move::TopToVillage,
                "VillageToHand" => Move::VillageToHand,
                "SetAsideDown" => Move::SetAsideDown(self.one_in(hand)?, Loc::Waiting(Group::haven(P0))),
                "TopToWaiting" => Move::TopToWaiting(Group::haven(P0)),
                "SelectAside" => {
                    let total = self.fx.z.size(hand);
                    if total == 0 {
                        return None;
                    }
                    self.select_some(hand, 1 + u16::from(n) % total.min(2));
                    Move::SelectedToWaiting(hand, HostSet::default(), Group::haven(P0))
                }
                "ReturnGroup" => Move::ReturnGroup(Group::haven(P0)),
                "StrandGroup" => Move::StrandGroup(Group::haven(P0)),
                "Strand" => Move::SetAsideDown(self.one_in(hand)?, Loc::Stranded(P0)),
                "Return" => Move::Return(self.one_in(Loc::Waiting(Group::haven(P0)))?, Group::haven(P0)),
                "StrandOne" => Move::StrandOne(self.one_in(Loc::Waiting(Group::haven(P0)))?, Group::haven(P0)),
                _ => return None,
            })
        }
    }

    /// Two worlds with the same public history and different hidden cards: P0's decks hold the
    /// same cards in different orders. After every move, whatever P1 can observe is compared
    /// (`Visible`, the moved count, a shown card, a revealed hand or pile); once it differs, P1
    /// can tell the worlds apart and the trial ends. While it is equal, P1's marks on P0's hand
    /// and discard pile must be equal too, or they carry what P1 did not observe. 20,000 trials of
    /// up to 40 moves, `Reveal` included; each verb is compared at least 300 times.
    #[test]
    fn marks_never_tell_apart_two_worlds_the_other_player_cannot() {
        const WEIGHTED: [&str; 37] = [
            "ShuffleHandIn",
            "ShuffleDiscardIn",
            "PilesToHand",
            "DiscardToDeckShown",
            "DiscardToHand",
            "AsideToHand",
            "AsideToHand",
            "DiscardFromTop",
            "Draw",
            "Draw",
            "Look",
            "Look",
            "Reveal",
            "Reveal",
            "Topdeck",
            "Topdeck",
            "DiscardToDeck",
            "PlaceKnown",
            "Gain",
            "Discard",
            "Trash",
            "SetAside",
            "RevealTopdeck",
            "DiscardMany",
            "DiscardManyFromTop",
            "DiscardManyFromTop",
            "Shuffle",
            "DeckToDiscard",
            "ShuffleAsideIntoDeck",
            "Cleanup",
            "RevealInPlace",
            "ShownToHand",
            "SetAsideDown",
            "SetAsideDown",
            "Return",
            "Return",
            "StrandOne",
        ];
        let k = kinds();
        let mut choose = Rng::new(0xbad_c0de);
        let (mut compared, mut ended, mut long) = (0u32, 0u32, 0u32);
        let mut per_verb = [0u32; TWO_WORLD_VERBS.len()];
        for trial in 0..20_000u64 {
            let (mut a, mut b) = (World::new(trial * 2 + 1, k), World::new(trial * 2 + 1_000_003, k));
            for w in [&mut a, &mut b] {
                for _ in 0..5 {
                    w.fx.apply(P0, Move::Draw);
                }
            }
            let mut steps = 0;
            for step in 0..40 {
                let v = if choose.below(10) < 8 {
                    let name = WEIGHTED[choose.below(WEIGHTED.len() as u32) as usize];
                    TWO_WORLD_VERBS.iter().position(|&n| n == name).expect("a listed verb")
                } else {
                    choose.below(TWO_WORLD_VERBS.len() as u32) as usize
                };
                let verb = TWO_WORLD_VERBS[v];
                let arg = (1 + choose.below(3) as u8, choose.below(1000) as usize, choose.below(3) as usize);
                let Some(ma) = a.two_world_move(verb, None, arg) else { continue };
                let shows = SHOWS_ITS_CARD.contains(&verb);
                let Some(mb) = b.two_world_move(verb, shows.then_some(ma), arg) else {
                    ended += 1;
                    break;
                };
                let before = [&a, &b].map(|w| w.fx.o(P0).discard);
                let (oa, ob) = (a.fx.apply(P0, ma), b.fx.apply(P0, mb));
                let (pa, pb) = (a.fx.o(P0), b.fx.o(P0));
                // The cards of a `DiscardFromTop`, which are all shown.
                let came = |now: &Counts, was: &Counts| now.0.iter().zip(was.0).map(|(n, w)| n - w).collect::<Vec<_>>();
                let several = matches!(ma, Move::DiscardFromTop(_));
                let told_apart = oa.moved != ob.moved
                    || (several && came(&pa.discard, &before[0]) != came(&pb.discard, &before[1]))
                    || (shows && oa.card != ob.card)
                    || (ma == Move::RevealHand && pa.hand != pb.hand)
                    || (ma == Move::RevealDiscard && pa.discard != pb.discard)
                    || visible_to_p1(&a.fx.z) != visible_to_p1(&b.fx.z);
                if told_apart {
                    ended += 1;
                    break;
                }
                compared += 1;
                steps += 1;
                per_verb[v] += 1;
                assert_eq!(
                    (pa.hand_seen, pa.discard_seen, pa.village_seen, pa.stranded_seen),
                    (pb.hand_seen, pb.discard_seen, pb.village_seen, pb.stranded_seen),
                    "trial {trial} step {step}: {ma:?} and {mb:?}: P1's marks tell apart two worlds it cannot\n\
                     hands {:?} and {:?}, discard piles {:?} and {:?}",
                    pa.hand,
                    pb.hand,
                    pa.discard,
                    pb.discard
                );
            }
            long += u32::from(steps >= 20);
        }
        println!(
            "two worlds: {compared} moves compared, {ended} trials ended by a visible difference, \
             {long} trials ran 20 or more comparable moves"
        );
        for (name, n) in TWO_WORLD_VERBS.iter().zip(per_verb) {
            println!("  {name}: {n}");
        }
        for (name, n) in TWO_WORLD_VERBS.iter().zip(per_verb) {
            assert!(n >= 300, "{name} compared {n} times");
        }
        assert!(compared > 20_000, "only {compared} comparable moves");
    }
}
