//! The log one player may see: every act of the game as that player saw it.
//!
//! A `PlayerLog` is built from acts the engine reports while it steps (`Journal`), never from a
//! `GameLog`'s events directly: an event records a choice or a chance outcome, not what moved or
//! who saw it. `GameLog::seen_by` replays the game with a journal and keeps what the viewer sees
//! of each act. The rule of what a player sees is one table (`row`), read with the move's
//! visibility (`zones::Move::vis`), which already decides who learns each card.
//!
//! What the viewer sees (design document, "プレイヤーが見るログ"):
//! - The viewer's own choices, in full. Of the other player's choices only the card named for a
//!   Wishing Well appears, which is said aloud; every other shows only through the acts it causes
//!   (a declined Reaction, a card kept at a question, an answer that plays every Treasure at once
//!   leave no entry of their own).
//! - Each act a player who knows its cards sees in full: a public act, and an act the viewer
//!   owns or makes for its owner in a possessed turn (`Vis::Owner` and `Vis::TopOnly`), and a
//!   hidden act of the viewer's own cards (`Vis::Hidden`).
//! - Of every other act, its verb, whose cards, how many, and the card on top of the owner's
//!   discard pile after it when the act changed the pile. Several cards discarded at once show
//!   their number and the top only (Q-0009). A top covered or taken away within the step is kept
//!   without its act (`Entry::Covered`). A known card moved up the deck shows nothing
//!   (`PlaceKnown`): the move is a choice of order made in secret.
//! - Each card played, and how (`Play`): put into play, played again while in play, or played
//!   from the Supply and left there. And each Boon or Hex, and the pile Obelisk drew.

use crate::chance::{Chance, DrawEvent, DrawPick, FateDeck};
use crate::decision::{Asker, Choice};
use crate::ids::{id, Artifact, CardId, Player, StateCard};
use crate::log::{GameLog, Mismatch};
use crate::state::KindTable;
use crate::zones::{Counts, Done, Loc, Move, Own, Vis};

/// What an act did, without the cards it named.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verb {
    Draw,
    Look,
    Reveal,
    RevealHand,
    RevealTop,
    RevealInPlace,
    TopToHand,
    RevealDiscard,
    LookDiscard,
    Gain,
    GainFromTrash,
    /// The card just gained, trashed or discarded, moved on by an effect of its window (Watchtower).
    TakeMoved,
    /// One of several cards discarded at once, shown (Tunnel).
    RevealDiscarded,
    Trash,
    Discard,
    Topdeck,
    RevealTopdeck,
    DiscardToDeck,
    DiscardToDeckShown,
    DiscardToHand,
    SetAside,
    /// A card of the open set-aside group to hand (Sage).
    AsideToHand,
    DiscardFromDeck,
    TrashFromDeck,
    PlaceKnown,
    DiscardTogether,
    TrashTogether,
    DiscardAside,
    ShuffleAsideIntoDeck,
    /// Cards of the hand (Donate) or the discard pile (Annex) shuffled into the deck.
    ShuffleIntoDeck,
    /// The deck and the discard pile to the hand (Donate).
    PilesToHand,
    DeckToDiscard,
    LeavePlay,
    /// A card in play trashed by its own instructions (Treasure Map).
    TrashThis,
    Shuffle,
    Cleanup,
    /// From play to the card's Supply pile, in Clean-up (Reckless); by way of the discard pile, which
    /// the log shows first, when something heard the card leave play.
    ReturnFromPlay,
    Inherit,
    /// Hand to a face-up mat (Island).
    ToMat,
    /// Deck top to the Native Village mat.
    TopToVillage,
    VillageToHand,
    /// Hand to a waiting effect's face-down cards, or to those none brings back (Haven).
    SetAsideDown,
    /// Such a card back to hand.
    Return,
    /// The controller of a possessed turn looks at the possessed player's face-down cards: the
    /// Native Village mat, the cards nothing brings back, or one card that waits set aside.
    LookFaceDown,
    ToTavern,
    /// Cards from the hand or the deck top into a play's own face-down group (Archive, Gear).
    /// Haven's cards are `SetAsideDown`.
    GroupAside,
    /// Cards of a play's own group back to hand.
    GroupReturn,
    /// Cards in play set aside face down under a waiting effect; which left play is public
    /// (Crypt).
    SetAsidePlayed,
    /// Every card of a waiting effect's group, to those none brings back.
    Stranded,
}

/// What a player who does not know an act's cards sees of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sight {
    /// Everything: the act is public.
    All,
    /// The verb, the owner, the number of cards, and the discard pile's new top.
    Count,
    /// No entry.
    Nothing,
}

/// The table: each move's verb and what a player who does not know its cards sees of it. Who
/// knows the cards is the move's visibility (`knows_all`).
fn row(m: Move) -> (Verb, Sight) {
    use Sight::{All, Count, Nothing};
    match m {
        Move::Draw => (Verb::Draw, Count),
        Move::Look(_) => (Verb::Look, Count),
        Move::Reveal(_) => (Verb::Reveal, All),
        Move::RevealHand => (Verb::RevealHand, All),
        Move::RevealTop => (Verb::RevealTop, All),
        Move::RevealInPlace(_) => (Verb::RevealInPlace, All),
        Move::TopToHand | Move::ShownToHand(..) => (Verb::TopToHand, All),
        Move::RevealDiscard => (Verb::RevealDiscard, All),
        Move::LookDiscard => (Verb::LookDiscard, Count),
        Move::Gain(..) => (Verb::Gain, All),
        Move::GainFromTrash(..) => (Verb::GainFromTrash, All),
        Move::TakeMoved(_, _, Loc::Supply) => (Verb::ReturnFromPlay, All),
        Move::TakeMoved(..) => (Verb::TakeMoved, All),
        Move::RevealDiscarded(_) => (Verb::RevealDiscarded, All),
        Move::Trash(_, Loc::DeckTop(..)) => (Verb::TrashFromDeck, All),
        Move::Trash(..) => (Verb::Trash, All),
        Move::Discard(_, Loc::DeckTop(..)) => (Verb::DiscardFromDeck, All),
        Move::Discard(..) => (Verb::Discard, All),
        Move::Topdeck(_) => (Verb::Topdeck, Count),
        Move::RevealTopdeck(_) => (Verb::RevealTopdeck, All),
        Move::DiscardToDeck(_) => (Verb::DiscardToDeck, Count),
        Move::DiscardToDeckShown(..) => (Verb::DiscardToDeckShown, All),
        Move::DiscardToHand(_, true) => (Verb::DiscardToHand, All),
        Move::DiscardToHand(_, false) => (Verb::DiscardToHand, Count),
        Move::SetAside(_) => (Verb::SetAside, All),
        Move::ToTavern(_) => (Verb::ToTavern, All),
        Move::AsideToHand(_) => (Verb::AsideToHand, All),
        Move::DiscardFromDeck(_) | Move::DiscardFromTop(_) => (Verb::DiscardFromDeck, All),
        Move::AsideToDeck(_, false) => (Verb::Topdeck, Count),
        Move::AsideToDeck(_, true) => (Verb::RevealTopdeck, All),
        Move::TrashFromDeck(_) => (Verb::TrashFromDeck, All),
        Move::PlaceKnown(..) => (Verb::PlaceKnown, Nothing),
        Move::DiscardMany(_) => (Verb::DiscardTogether, Count),
        Move::TrashMany(_) => (Verb::TrashTogether, All),
        Move::DiscardAside(_) => (Verb::DiscardAside, All),
        Move::ShuffleAsideIntoDeck => (Verb::ShuffleAsideIntoDeck, Count),
        Move::ShuffleIntoDeck(_) => (Verb::ShuffleIntoDeck, Count),
        Move::PilesToHand => (Verb::PilesToHand, Count),
        Move::DeckToDiscard => (Verb::DeckToDiscard, Count),
        Move::LeavePlay(_, Loc::Trash) => (Verb::TrashThis, All),
        Move::LeavePlay(..) => (Verb::LeavePlay, All),
        Move::Shuffle => (Verb::Shuffle, Count),
        Move::Cleanup(_) => (Verb::Cleanup, Count),
        Move::ReturnFromPlay(..) => (Verb::ReturnFromPlay, All),
        Move::Inherit(_) => (Verb::Inherit, All),
        Move::ToMat(..) => (Verb::ToMat, All),
        Move::TopToVillage => (Verb::TopToVillage, Count),
        Move::VillageToHand => (Verb::VillageToHand, Count),
        Move::SetAsideDown(..) => (Verb::SetAsideDown, Count),
        Move::Return(_, g) if g.is_haven() => (Verb::Return, Count),
        Move::Return(..) | Move::ReturnGroup(_) => (Verb::GroupReturn, Count),
        Move::TopToWaiting(_) => (Verb::GroupAside, Count),
        Move::SelectedToWaiting(Loc::InPlay(_), ..) => (Verb::SetAsidePlayed, All),
        Move::SelectedToWaiting(..) => (Verb::GroupAside, Count),
        Move::StrandOne(..) | Move::StrandGroup(_) => (Verb::Stranded, Count),
        Move::LookMat(_) | Move::LookWaiting(..) => (Verb::LookFaceDown, Count),
    }
}

/// Who knows every card of a move: everybody for a public one; its owner and whoever controls
/// the owner's turn for one the owner sees (`zones::learners`); its owner alone for a hidden
/// one, whose cards the owner knew before (a shuffle, a whole deck discarded), and which the
/// controller of a possessed turn does not learn (Q-0010, choice A).
fn knows_all(vis: Vis, owner: Player, controller: Player) -> [bool; Player::COUNT] {
    [Player::P0, Player::P1].map(|p| match vis {
        Vis::Public => true,
        Vis::Owner | Vis::TopOnly => p == owner || p == controller,
        Vis::Hidden => p == owner,
    })
}

/// One act in full, as the engine performed it. Only a `Journal` holds acts, and only
/// `Journal::seen_by`, `Journal::in_order_seen_by` and `Journal::latest_turn_seen_by` read them.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Act {
    Moved {
        player: Player,
        verb: Verb,
        sight: Sight,
        knows: [bool; Player::COUNT],
        count: u16,
        cards: Vec<CardId>,
        top: Option<CardId>,
        /// Whether the act changed `player`'s discard pile, also when it left it empty.
        pile: bool,
    },
    Played {
        player: Player,
        card: CardId,
        how: Play,
    },
    Fate {
        deck: FateDeck,
        index: u8,
    },
    Bought {
        player: Player,
        event: CardId,
    },
    Received {
        player: Player,
        fate: CardId,
    },
    State {
        player: Player,
        state: StateCard,
        taken: bool,
    },
    Took {
        player: Player,
        artifact: Artifact,
    },
    TurnedUp {
        card: CardId,
    },
}

/// How a card was played. Every play is public, so every viewer sees it in full.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Play {
    /// Put into play from where it lay (`Zones::enter_play`): from the hand, by Throne Room's
    /// first play, from the deck by Vassal, called from the Tavern mat.
    Entered,
    /// Played again while it is in play: Throne Room's second play, Royal Carriage's replay.
    /// The card is the one the first play put into play.
    Again,
    /// Played from the Supply and left there: Band of Misfits, Overlord. The card is the Supply
    /// card played; the card that played it is the latest `Played` entry before it (the play
    /// of the Supply card is its instructions, which run straight after its own play).
    Supply,
    /// Way of the Mouse's set-aside card, played by the Way and left set aside. The card that
    /// used the Way is the latest `Played` entry before it, so "played, then played aside" is a
    /// play by the Way.
    Aside,
}

/// One entry of a player's log: what that player saw of one act or did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Entry {
    /// A choice of the viewer's own.
    Chose(Choice),
    /// Cards of `player` moved, looked at or shown. `cards` are the ones the viewer saw, in the
    /// order of their kinds (empty when the viewer saw none); `count` is how many the act took;
    /// `top` is the card on top of `player`'s discard pile after the act, when no later act of the
    /// step changed the pile.
    Moved { player: Player, verb: Verb, count: u16, cards: Vec<CardId>, top: Option<CardId> },
    /// The cards that lay on top of `player`'s discard pile during a step and were covered or taken
    /// away before its end, less those the acts show in `cards`, in the order of their kinds. The
    /// viewer saw each; which act put which one there is not kept, as an observation keeps none.
    Covered { player: Player, tops: Vec<CardId> },
    /// A card of `player` played, and how.
    Played { player: Player, card: CardId, how: Play },
    /// A Boon or Hex turned over, or Obelisk's pile drawn at setup: its deck and its index there.
    Fate { deck: FateDeck, index: u8 },
    /// An Event or a Project `player` bought. Public; nothing is gained.
    Bought { player: Player, event: CardId },
    /// A Boon or Hex `player` received, whether one of Druid's three Boons or one turned over just
    /// before (`Fate`). Public.
    Received { player: Player, fate: CardId },
    /// `player` took a side of a State (`taken`), or returned it. Public.
    State { player: Player, state: StateCard, taken: bool },
    /// `player` took an Artifact they did not hold, from the other player when they held it.
    /// Public.
    Took { player: Player, artifact: Artifact },
    /// The next card of a shuffled Supply pile (Ruins, Knights), turned up when the one above it left,
    /// or at setup. Public.
    TurnedUp { card: CardId },
}

/// The acts of a game in full, in the order the engine performed them, kept while a `Chance`
/// that returns one from `Chance::journal` steps the game. Nothing outside the engine can read
/// it: it gives a player only what that player saw (`PlayerLog`).
#[derive(Clone, Default, Debug)]
pub struct Journal {
    acts: Vec<Act>,
    /// A card a move has turned up on a Supply pile: its act follows the move's.
    turned: Option<CardId>,
    /// How many of the acts came before the latest turn began.
    before_turn: usize,
    /// Keeps no act that moves a card (`Journal::of_plays`).
    plays_only: bool,
}

/// The multiset `a` less `b`, as card ids, sorted, as `merge` leaves the cards of two acts: one act
/// that moves several cards and two acts that share them list the same.
fn less(kinds: &KindTable, a: &Counts, b: &Counts) -> Vec<CardId> {
    let mut out = Vec::new();
    for (k, n) in a.iter() {
        for _ in b.get(k)..n {
            out.push(kinds.id_of(k));
        }
    }
    out.sort();
    out
}

impl Journal {
    /// A journal of what was played, bought, received and turned over, without the moves: they
    /// cost a copy of the owner's zones each.
    pub(crate) fn of_plays() -> Journal {
        Journal { plays_only: true, ..Journal::default() }
    }

    pub(crate) fn keeps_moves(&self) -> bool {
        !self.plays_only
    }

    /// A move `owner`'s cards made, with `controller` deciding for `owner`, given the owner's
    /// zones and the trash before and after it (`Zones::apply`). An act that moved nothing is
    /// not kept.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn moved(
        &mut self,
        kinds: &KindTable,
        owner: Player,
        controller: Player,
        m: Move,
        out: Done,
        (before, trash_before): (&Own, &Counts),
        (after, trash_after): (&Own, &Counts),
    ) {
        if out.moved == 0 {
            return;
        }
        let none = Counts::default();
        let cards = match m {
            Move::Look(_) | Move::RevealInPlace(_) => {
                let len = after.deck.len as usize;
                let cells = &after.deck.cells[len.saturating_sub(out.moved as usize)..len];
                let mut c: Vec<CardId> = cells.iter().filter_map(|c| c.card()).map(|(k, _)| kinds.id_of(k)).collect();
                c.sort();
                c
            }
            Move::RevealHand => less(kinds, &after.hand, &none),
            Move::RevealDiscard | Move::LookDiscard => less(kinds, &after.discard, &none),
            Move::DiscardMany(_)
            | Move::Cleanup(_)
            | Move::DiscardAside(_)
            | Move::DiscardFromTop(_)
            | Move::DeckToDiscard => less(kinds, &after.discard, &before.discard),
            Move::TrashMany(_) => {
                let mut c = less(kinds, trash_after, trash_before);
                c.extend(less(kinds, &after.possessed_trash, &before.possessed_trash));
                c.sort();
                c
            }
            Move::Shuffle => less(kinds, &before.discard, &after.discard),
            Move::ShuffleAsideIntoDeck => less(kinds, &before.aside, &after.aside),
            Move::ShuffleIntoDeck(Loc::Hand(_)) => less(kinds, &before.hand, &after.hand),
            Move::ShuffleIntoDeck(_) => less(kinds, &before.discard, &after.discard),
            Move::VillageToHand | Move::LookMat(Loc::VillageMat(_)) => less(kinds, &before.village, &none),
            Move::LookMat(_) => less(kinds, &before.stranded, &none),
            Move::SelectedToWaiting(..) => less(kinds, &before.selected, &after.selected),
            Move::ReturnGroup(_) | Move::PilesToHand => less(kinds, &after.hand, &before.hand),
            Move::StrandGroup(_) => less(kinds, &after.stranded, &before.stranded),
            Move::ReturnFromPlay(_, k) | Move::DiscardToDeckShown(k, _) => vec![kinds.id_of(k); out.moved as usize],
            _ => out.card.map(|k| kinds.id_of(k)).into_iter().collect(),
        };
        let changed = (before.discard_top, before.discard.total()) != (after.discard_top, after.discard.total());
        let top = after.discard_top.filter(|_| changed).map(|k| kinds.id_of(k));
        let (verb, sight) = row(m);
        let mut knows = knows_all(m.vis(), owner, controller);
        // The mark goes with the card where a player who had seen it knows that it is the one
        // returned (`Zones::forget_waiting`).
        if matches!(m, Move::Return(..)) && after.hand_seen.total() > before.hand_seen.total() {
            knows = [true; Player::COUNT];
        }
        // Everybody saw the top of the pile go (`Own::lost_top`).
        if matches!(m, Move::DiscardToDeck(_) | Move::DiscardToHand(_, false))
            && before.discard_top != after.discard_top
        {
            knows = [true; Player::COUNT];
        }
        self.acts.push(Act::Moved { player: owner, verb, sight, knows, count: out.moved, cards, top, pile: changed });
        self.acts.extend(self.turned.take().map(|card| Act::TurnedUp { card }));
    }

    /// `card` is turned up on its Supply pile, by a move whose own act comes next (`moved`).
    pub(crate) fn turned_up(&mut self, card: CardId) {
        self.turned = Some(card);
    }

    /// Setup has laid a shuffled pile: the card turned up on it belongs to no move.
    pub(crate) fn pile_laid(&mut self) {
        self.acts.extend(self.turned.take().map(|card| Act::TurnedUp { card }));
    }

    pub(crate) fn fate(&mut self, deck: FateDeck, index: u8) {
        self.acts.push(Act::Fate { deck, index });
    }

    /// A turn begins (`EngineFrame::StartTurn`): the acts that follow are its own.
    pub(crate) fn turn_began(&mut self) {
        self.before_turn = self.acts.len();
    }

    /// A card `owner` put into play (`Zones::enter_play`).
    pub(crate) fn played(&mut self, owner: Player, card: CardId) {
        self.acts.push(Act::Played { player: owner, card, how: Play::Entered });
    }

    /// An Event or a Project `player` bought (`turn::buy_landscape`).
    pub(crate) fn bought(&mut self, player: Player, event: CardId) {
        self.acts.push(Act::Bought { player, event });
    }

    /// A Boon or Hex `player` received (`Step::ReceiveBoon`, `Step::ReceiveHex`).
    pub(crate) fn received(&mut self, player: Player, fate: CardId) {
        self.acts.push(Act::Received { player, fate });
    }

    /// A side of a State `player` took or returned (`Step::TakeState`, `Step::ReturnState`).
    pub(crate) fn state(&mut self, player: Player, state: StateCard, taken: bool) {
        self.acts.push(Act::State { player, state, taken });
    }

    /// An Artifact changed hands (`Step::TakeArtifact`).
    pub(crate) fn took(&mut self, player: Player, artifact: Artifact) {
        self.acts.push(Act::Took { player, artifact });
    }

    /// A card of `owner` played where it lies, `how`: again while in play, or from the Supply.
    pub(crate) fn played_in_place(&mut self, owner: Player, card: CardId, how: Play) {
        self.acts.push(Act::Played { player: owner, card, how });
    }

    /// Every act of the step in full, merged as `seen_by` merges: what a viewer who knew every
    /// card would see. For the tests of the rule.
    #[cfg(test)]
    pub(crate) fn seen_in_full(&self) -> Vec<Entry> {
        let all = Journal {
            plays_only: false,
            acts: self
                .acts
                .iter()
                .map(|a| match a {
                    Act::Moved { player, verb, count, cards, top, pile, .. } => Act::Moved {
                        player: *player,
                        verb: *verb,
                        sight: Sight::All,
                        knows: [true; Player::COUNT],
                        count: *count,
                        cards: cards.clone(),
                        top: *top,
                        pile: *pile,
                    },
                    other => other.clone(),
                })
                .collect(),
            ..Journal::default()
        };
        all.seen_by(Player::P0)
    }

    /// What `viewer` saw of the acts kept so far, which are then dropped.
    pub(crate) fn drain_seen_by(&mut self, viewer: Player) -> Vec<Entry> {
        let seen = self.seen_by(viewer);
        *self = Journal { plays_only: self.plays_only, ..Journal::default() };
        seen
    }

    /// What `viewer` saw of each act kept so far, one entry an act, in the order performed. For
    /// the self-check's record of a shown card, which must know whether a draw came after the
    /// reveal. Never for a player: a player's log keeps no such order (`sort_moved`).
    pub(crate) fn in_order_seen_by(&self, viewer: Player) -> Vec<Entry> {
        self.acts.iter().filter_map(|a| seen(a, viewer)).collect()
    }

    /// `in_order_seen_by` of the acts of the latest turn alone, for the self-check's record of a
    /// State's return, which holds for the turn it came in: a step can end one turn, or more, and
    /// stop in the next. The turn's start is marked and not read from the Clean-up, which leaves
    /// no act when it moves no card.
    pub(crate) fn latest_turn_seen_by(&self, viewer: Player) -> Vec<Entry> {
        self.acts[self.before_turn..].iter().filter_map(|a| seen(a, viewer)).collect()
    }

    /// What `viewer` saw of the acts of one step, by the table's rule, with the acts of one
    /// verb and one player made one entry (`merge`), and the step's entries put in a fixed
    /// order (`sort_moved`). A discard pile's top is kept with the last act that changed the pile;
    /// the tops before it are together in one entry (`Entry::Covered`).
    pub(crate) fn seen_by(&self, viewer: Player) -> Vec<Entry> {
        let mut entries: Vec<Entry> = Vec::new();
        let mut changed_later = [false; Player::COUNT];
        let mut covered: [Vec<CardId>; Player::COUNT] = Default::default();
        for a in self.acts.iter().rev() {
            let mut e = seen(a, viewer);
            if let Act::Moved { player, pile: true, .. } = a {
                let p = player.index();
                let later = std::mem::replace(&mut changed_later[p], true);
                if let (true, Some(Entry::Moved { cards, top, .. })) = (later, &mut e) {
                    covered[p].extend(top.take().filter(|t| !cards.contains(t)));
                }
            }
            entries.extend(e);
        }
        let mut out: Vec<Entry> = Vec::new();
        for e in entries.into_iter().rev() {
            if let Some(e) = out.iter_mut().try_fold(e, |e, last| merge(last, e)) {
                out.push(e);
            }
        }
        for (player, mut tops) in [Player::P0, Player::P1].into_iter().zip(covered) {
            tops.sort();
            out.extend((!tops.is_empty()).then_some(Entry::Covered { player, tops }));
        }
        sort_moved(&mut out);
        out
    }
}

/// Where a verb stands in a step's entries. This is the one place the order is written: a step's
/// moved entries are put in this order, then by player, whatever order the acts happened in. A
/// doubled card (Throne Room on Bandit) can do the same things in a different order in two worlds
/// the viewer cannot tell apart, and an observation keeps no trace of the order; so the log must
/// not either. The order is that of the common single act: a cleanup, a shuffle, then what is
/// drawn, looked at or revealed, then what is trashed, gained, discarded, put on the deck, and
/// what leaves play for another place than the discard pile.
fn rank(verb: Verb) -> u8 {
    match verb {
        Verb::Cleanup => 0,
        Verb::Shuffle => 1,
        Verb::Draw => 2,
        Verb::Look => 3,
        Verb::LookDiscard => 4,
        Verb::Reveal => 5,
        Verb::RevealHand => 6,
        Verb::RevealTop => 7,
        Verb::RevealInPlace => 8,
        Verb::RevealDiscard => 9,
        Verb::RevealTopdeck => 10,
        Verb::TopToHand => 11,
        Verb::SetAside => 12,
        Verb::Trash => 13,
        Verb::TrashFromDeck => 14,
        Verb::TrashTogether => 15,
        Verb::Gain => 16,
        Verb::Inherit => 17,
        Verb::Discard => 18,
        Verb::DiscardFromDeck => 19,
        Verb::DiscardTogether => 20,
        Verb::DiscardAside => 21,
        Verb::DeckToDiscard => 22,
        Verb::Topdeck => 23,
        Verb::DiscardToDeck => 24,
        Verb::DiscardToDeckShown => 25,
        Verb::ShuffleAsideIntoDeck => 26,
        Verb::PlaceKnown => 27,
        Verb::LeavePlay => 28,
        Verb::ReturnFromPlay => 29,
        Verb::ToMat => 30,
        Verb::TopToVillage => 31,
        Verb::VillageToHand => 32,
        Verb::SetAsideDown => 33,
        Verb::Return => 34,
        Verb::LookFaceDown => 35,
        Verb::TrashThis => 36,
        Verb::ToTavern => 37,
        Verb::AsideToHand => 38,
        Verb::SetAsidePlayed => 39,
        Verb::Stranded => 40,
        Verb::GroupAside => 41,
        Verb::GroupReturn => 42,
        Verb::DiscardToHand => 43,
        Verb::GainFromTrash => 44,
        Verb::TakeMoved => 45,
        Verb::RevealDiscarded => 46,
        Verb::ShuffleIntoDeck => 47,
        Verb::PilesToHand => 48,
    }
}

/// Puts the entries of one step in a fixed order: first the entries that keep their places,
/// each card played and each Boon or Hex, in the order the engine made them; then the moved
/// entries, in the order of `rank`, then by player; then the covered tops. Each (player, verb) is
/// one entry by now (`merge`), so the order is total and depends on no act's place in the step.
/// Plays and Boons are public, so their order is too; where a move fell between two of them is not, when a card
/// plays a card it found among hidden ones (the moves of a doubled Bandit and those that found
/// the card stand between plays in an order the zones do not keep), so the moves do not keep
/// places among them.
fn sort_moved(entries: &mut [Entry]) {
    if plant::first_act_order() {
        return;
    }
    entries.sort_by_key(|e| match e {
        Entry::Moved { player, verb, .. } => (true, rank(*verb), player.index()),
        Entry::Covered { player, .. } => (true, u8::MAX, player.index()),
        Entry::Chose(_)
        | Entry::Played { .. }
        | Entry::Fate { .. }
        | Entry::Bought { .. }
        | Entry::Received { .. }
        | Entry::State { .. }
        | Entry::Took { .. }
        | Entry::TurnedUp { .. } => (false, 0, 0),
    });
}

/// Appends the entries of one step to a log, the first folded into the log's last entry when
/// both moved cards of one player with one verb (`merge`): a decision of the other player that
/// leaves no entry (a card kept at Library's question) does not split a draw in two. An entry whose
/// `top` its `cards` do not show stays as it is: the merged entry would lose that card.
pub(crate) fn append(log: &mut Vec<Entry>, step: Vec<Entry>) {
    let mut step = step.into_iter();
    let Some(first) = step.next() else { return };
    let first = match log.last_mut() {
        Some(Entry::Moved { cards, top: Some(top), .. }) if !cards.contains(top) => Some(first),
        Some(last) => merge(last, first),
        None => Some(first),
    };
    log.extend(first);
    log.extend(step);
}

/// Folds `e` into `into` when both moved cards of one player with one verb: one entry with the
/// cards sorted, the counts summed and the later top. A step's moves of one verb are one entry,
/// as the site writes a draw of several cards as one line; and which of them took which cards
/// is not kept. An observation keeps no order of the cards that reached one zone in a step, nor
/// how two plays of one card split them (Throne Room on Bandit), and two worlds that differ only
/// in that must log the same. Returns `e` when it is another entry.
fn merge(into: &mut Entry, e: Entry) -> Option<Entry> {
    match (into, e) {
        (
            Entry::Moved { player, verb, count, cards, top },
            Entry::Moved { player: p, verb: v, count: n, cards: more, top: t },
        ) if *player == p && *verb == v => {
            *count = count.saturating_add(n);
            cards.extend(more);
            cards.sort();
            *top = t.or(*top);
            None
        }
        (_, e) => Some(e),
    }
}

fn seen(a: &Act, viewer: Player) -> Option<Entry> {
    Some(match a {
        Act::Moved { player, verb, sight, knows, count, cards, top, .. } => {
            let full = knows[viewer.index()] || *sight == Sight::All;
            if !full && *sight == Sight::Nothing {
                return None;
            }
            let cards = if full { cards.clone() } else { plant::cards(*verb, cards) };
            Entry::Moved { player: *player, verb: *verb, count: *count, cards, top: *top }
        }
        &Act::Played { player, card, how } => Entry::Played { player, card, how },
        &Act::Fate { deck, index } => Entry::Fate { deck, index },
        &Act::Bought { player, event } => Entry::Bought { player, event },
        &Act::Received { player, fate } => Entry::Received { player, fate },
        &Act::State { player, state, taken } => Entry::State { player, state, taken },
        &Act::Took { player, artifact } => Entry::Took { player, artifact },
        &Act::TurnedUp { card } => Entry::TurnedUp { card },
    })
}

/// Test-only leaks for the checks of the derivation: each shows a card the rule hides, and the
/// pair checks must catch it. Off outside tests, where it shows nothing.
#[cfg(not(test))]
mod plant {
    use super::{CardId, Verb};
    pub(super) fn cards(_: Verb, _: &[CardId]) -> Vec<CardId> {
        Vec::new()
    }
    pub(super) fn choice(_: crate::ids::Player, _: crate::ids::Player) -> bool {
        false
    }
    pub(super) fn first_act_order() -> bool {
        false
    }
}

#[cfg(test)]
pub(crate) mod plant {
    use super::{CardId, Verb};
    use std::cell::Cell;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(crate) enum Plant {
        None,
        /// The other player's choices appear.
        Choices,
        /// Every card of a several-at-once discard is shown to everybody.
        DiscardedTogether,
        /// The cards the other player draws are shown.
        Draws,
        /// The card the other player puts on the deck is shown.
        Topdecked,
        /// A step's moved entries stay in the order of each verb's first act (`sort_moved` does
        /// nothing), as the log did before it had a fixed order.
        FirstActOrder,
    }

    thread_local! {
        static PLANT: Cell<Plant> = const { Cell::new(Plant::None) };
    }

    /// Runs `f` with `p` planted on this thread.
    pub(crate) fn with<T>(p: Plant, f: impl FnOnce() -> T) -> T {
        let before = PLANT.with(|c| c.replace(p));
        let out = f();
        PLANT.with(|c| c.set(before));
        out
    }

    pub(super) fn cards(verb: Verb, cards: &[CardId]) -> Vec<CardId> {
        let shown = match PLANT.with(Cell::get) {
            Plant::DiscardedTogether => matches!(verb, Verb::DiscardTogether | Verb::Cleanup),
            Plant::Draws => verb == Verb::Draw,
            Plant::Topdecked => matches!(verb, Verb::Topdeck | Verb::DiscardToDeck),
            Plant::None | Plant::Choices | Plant::FirstActOrder => false,
        };
        if shown {
            cards.to_vec()
        } else {
            Vec::new()
        }
    }

    pub(super) fn choice(actor: crate::ids::Player, viewer: crate::ids::Player) -> bool {
        actor != viewer && PLANT.with(Cell::get) == Plant::Choices
    }

    pub(super) fn first_act_order() -> bool {
        PLANT.with(Cell::get) == Plant::FirstActOrder
    }
}

/// Whether `viewer`'s log shows a choice that `actor` made when `asker` asked: its own, and the
/// card named for a Wishing Well, which is said aloud (`docs/rules/cards/intrigue.md`).
pub(crate) fn shows_choice(actor: Player, asker: Asker, viewer: Player) -> bool {
    actor == viewer || asker == Asker::Card(id::WISHING_WELL) || plant::choice(actor, viewer)
}

/// A `Chance` that keeps a journal of the acts of the steps it answers, and answers as `inner`.
pub(crate) struct Watched<C: Chance> {
    pub(crate) inner: C,
    pub(crate) journal: Journal,
}

impl<C: Chance> Chance for Watched<C> {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        self.inner.card(ev)
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        let index = self.inner.fate(deck, remaining);
        self.journal.fate(deck, index);
        index
    }

    fn journal(&mut self) -> Option<&mut Journal> {
        Some(&mut self.journal)
    }
}

/// The log of a game as one player saw it: that player's choices, and each act as the table
/// lets that player see it. Its own type, distinct from `GameLog`, so that code handed one
/// cannot read the other.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlayerLog {
    viewer: Player,
    entries: Vec<Entry>,
}

impl PlayerLog {
    pub fn viewer(&self) -> Player {
        self.viewer
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

impl GameLog {
    /// The log `viewer` may see of this game: the game replayed, and of each step `viewer`'s own
    /// choice and what `viewer` saw of its acts. The first event that does not fit, as `replay`.
    pub fn seen_by(&self, viewer: Player) -> Result<PlayerLog, Mismatch> {
        let (_, entries) = crate::log::run(self, Some(viewer))?;
        Ok(PlayerLog { viewer, entries })
    }
}

#[cfg(test)]
mod tests {
    use super::plant::{with, Plant};
    use super::*;
    use crate::chance::{DrawKind, Rng};
    use crate::log::{Event, Recorder};
    use crate::observe::Observation;
    use crate::selfcheck::kit::*;
    use crate::selfcheck::{choose, random_kingdom, Agent, Capped};
    use crate::setup::Kingdom;
    use crate::state::{HostSet, Rules};
    use crate::turn::{GainTo, Step};
    use crate::zones::{Group, Loc as L};

    /// How many kinds of move there are: the numbers of `listed` are 0 to `MOVES` less one.
    const MOVES: usize = 55;

    /// A number for each kind of move, in a match with no wildcard: a new kind of move does not
    /// compile until it has a number, and the list in the test below is complete only when it
    /// holds exactly one move of each number from 0 to `MOVES` less one.
    fn listed(m: Move) -> usize {
        match m {
            Move::Draw => 0,
            Move::Look(_) => 1,
            Move::Reveal(_) => 2,
            Move::RevealHand => 3,
            Move::RevealTop => 4,
            Move::RevealInPlace(_) => 5,
            Move::TopToHand => 6,
            Move::RevealDiscard => 7,
            Move::LookDiscard => 8,
            Move::Gain(..) => 9,
            Move::Trash(..) => 10,
            Move::Discard(..) => 11,
            Move::Topdeck(_) => 12,
            Move::RevealTopdeck(_) => 13,
            Move::DiscardToDeck(_) => 14,
            Move::DiscardToDeckShown(..) => 15,
            Move::SetAside(_) => 16,
            Move::DiscardFromDeck(_) => 17,
            Move::TrashFromDeck(_) => 18,
            Move::PlaceKnown(..) => 19,
            Move::DiscardMany(_) => 20,
            Move::TrashMany(_) => 21,
            Move::DiscardAside(_) => 22,
            Move::ShuffleAsideIntoDeck => 23,
            Move::DeckToDiscard => 24,
            Move::LeavePlay(..) => 25,
            Move::Shuffle => 26,
            Move::Cleanup(_) => 27,
            Move::Inherit(_) => 28,
            Move::ReturnFromPlay(..) => 29,
            Move::ToMat(..) => 30,
            Move::TopToVillage => 31,
            Move::VillageToHand => 32,
            Move::SetAsideDown(..) => 33,
            Move::Return(..) => 34,
            Move::LookMat(_) => 35,
            Move::LookWaiting(..) => 36,
            Move::ToTavern(_) => 37,
            Move::AsideToHand(_) => 38,
            Move::DiscardFromTop(_) => 39,
            Move::AsideToDeck(_, false) => 40,
            Move::AsideToDeck(_, true) => 41,
            Move::TopToWaiting(_) => 42,
            Move::SelectedToWaiting(..) => 43,
            Move::ReturnGroup(_) => 44,
            Move::StrandGroup(_) => 45,
            Move::StrandOne(..) => 52,
            Move::ShownToHand(..) => 46,
            Move::DiscardToHand(_, true) => 47,
            Move::DiscardToHand(_, false) => 48,
            Move::GainFromTrash(..) => 49,
            Move::TakeMoved(..) => 50,
            Move::RevealDiscarded(_) => 51,
            Move::ShuffleIntoDeck(_) => 53,
            Move::PilesToHand => 54,
        }
    }

    /// How many ways of playing a card there are (`Play`).
    const PLAYS: usize = 4;

    /// A number for each way of playing, in a match with no wildcard, as `listed` for moves.
    fn listed_play(how: Play) -> usize {
        match how {
            Play::Entered => 0,
            Play::Again => 1,
            Play::Supply => 2,
            Play::Aside => 3,
        }
    }

    /// The table agrees with each move's visibility: a public move is seen whole by everybody;
    /// a move only its owner sees, a hidden one, and a several-at-once discard show the others
    /// a count, or nothing for a card moved up the deck. Each way of playing a card shows
    /// everybody the card and how it was played.
    #[test]
    fn the_table_shows_the_other_player_what_each_move_s_visibility_allows() {
        let k = Slot::FIRST;
        let mut g = Game::new(&[]);
        let copper = g.s.slot_of(id::COPPER).expect("in every game");
        let kinds = g.s.kinds;
        let played = g.s.zones.enter_play(&kinds, P0, copper, L::Hand(P0), HostSet::EMPTY, &mut g.rng).expect("room");
        let moves = [
            Move::Draw,
            Move::Look(2),
            Move::Reveal(k),
            Move::RevealHand,
            Move::RevealTop,
            Move::RevealInPlace(2),
            Move::TopToHand,
            Move::RevealDiscard,
            Move::LookDiscard,
            Move::Gain(k, GainTo::Discard),
            Move::Trash(k, L::Hand(P0)),
            Move::Discard(k, L::Hand(P0)),
            Move::Topdeck(k),
            Move::RevealTopdeck(k),
            Move::DiscardToDeck(k),
            Move::DiscardToDeckShown(k, 1),
            Move::SetAside(k),
            Move::ToTavern(k),
            Move::AsideToDeck(k, false),
            Move::AsideToDeck(k, true),
            Move::DiscardFromDeck(0),
            Move::TrashFromDeck(0),
            Move::PlaceKnown(k, 0, 2),
            Move::DiscardMany(L::Hand(P0)),
            Move::TrashMany(L::Hand(P0)),
            Move::DiscardAside(1),
            Move::ShuffleAsideIntoDeck,
            Move::DeckToDiscard,
            Move::LeavePlay(played, L::Trash),
            Move::Shuffle,
            Move::Cleanup(HostSet::EMPTY),
            Move::Inherit(k),
            Move::ReturnFromPlay(HostSet::EMPTY, copper),
            Move::ToMat(k, L::IslandMat(P0)),
            Move::TopToVillage,
            Move::VillageToHand,
            Move::SetAsideDown(k, L::Waiting(Group::haven(P0))),
            Move::Return(k, Group::haven(P0)),
            Move::TopToWaiting(Group::haven(P0)),
            Move::SelectedToWaiting(L::InPlay(P0), Default::default(), Group::haven(P0)),
            Move::ReturnGroup(Group::haven(P0)),
            Move::StrandGroup(Group::haven(P0)),
            Move::StrandOne(k, Group::haven(P0)),
            Move::LookMat(L::VillageMat(P0)),
            Move::LookWaiting(k, Group::haven(P0)),
            Move::AsideToHand(k),
            Move::DiscardFromTop(1),
            Move::ShownToHand(k, 2),
            Move::DiscardToHand(k, true),
            Move::DiscardToHand(k, false),
            Move::GainFromTrash(k, GainTo::Discard),
            Move::TakeMoved(k, L::Hand(P0), L::Deck(P0)),
            Move::RevealDiscarded(k),
            Move::ShuffleIntoDeck(L::Discard(P0)),
            Move::PilesToHand,
        ];
        let mut seen = [false; MOVES];
        for m in moves {
            let at = listed(m);
            assert!(
                at < MOVES && !seen[at],
                "{m:?} is numbered {at} in `listed`, which `MOVES` or an earlier move already holds"
            );
            seen[at] = true;
        }
        assert!(seen.iter().all(|&s| s), "a kind of move is missing from the list: {seen:?}");
        let plays = [Play::Entered, Play::Again, Play::Supply, Play::Aside];
        let mut seen = [false; PLAYS];
        for how in plays {
            let at = listed_play(how);
            assert!(
                at < PLAYS && !seen[at],
                "{how:?} is numbered {at} in `listed_play`, which `PLAYS` or an earlier play already holds"
            );
            seen[at] = true;
            // Every play is public: the other player sees it as its owner does.
            let acts = vec![Act::Played { player: P0, card: id::VILLAGE, how }];
            let journal = Journal { acts, ..Journal::default() };
            let entry = Entry::Played { player: P0, card: id::VILLAGE, how };
            assert_eq!([journal.seen_by(P0), journal.seen_by(P1)], [vec![entry.clone()], vec![entry]], "{how:?}");
        }
        assert!(seen.iter().all(|&s| s), "a way of playing is missing from the list: {seen:?}");
        for m in moves {
            let (_, sight) = row(m);
            match m.vis() {
                Vis::Public => assert_eq!(sight, Sight::All, "{m:?}"),
                Vis::TopOnly | Vis::Hidden => assert_eq!(sight, Sight::Count, "{m:?}"),
                Vis::Owner => assert!(matches!(sight, Sight::Count | Sight::Nothing), "{m:?}"),
            }
        }
    }

    /// The card shown on top of a several-at-once discard is a Copper when one was discarded,
    /// else the lowest kind, so that worlds that differ below the top show the same top (as
    /// `obscheck`'s `WorldChance`).
    struct LowTop(Capped);

    impl Chance for LowTop {
        fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
            let copper = ev.pool.iter().find(|&(k, _)| ev.kinds.id_of(k) == id::COPPER);
            match (ev.kind, copper.or(ev.pool.iter().next())) {
                (DrawKind::Top, Some((k, _))) => DrawPick(k),
                _ => self.0.card(ev),
            }
        }

        fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
            self.0.fate(deck, remaining)
        }
    }

    /// Plays `g` with `choose` up to `viewer`'s decision number `n` (0 is the one it is at, if
    /// `viewer`'s), and returns `viewer`'s observation there and its log of the steps taken.
    fn played_to(
        viewer: Player,
        mut g: Game,
        n: usize,
        choose: &mut impl FnMut(&Game) -> Choice,
    ) -> (Observation, Vec<Entry>) {
        let mut log = Vec::new();
        let mut own = 0;
        for _ in 0..80 {
            let d = g.s.decision().expect("a game in progress");
            if d.actor == viewer {
                if own == n {
                    return (g.s.observe(viewer), log);
                }
                own += 1;
            }
            let c = choose(&g);
            let mut step = shows_choice(d.actor, d.kind.asker, viewer).then_some(Entry::Chose(c)).into_iter().collect();
            let mut chance = Watched { inner: LowTop(g.rng), journal: Journal::default() };
            g.s.step(c, &mut chance).unwrap_or_else(|e| panic!("{c:?}: {e:?}"));
            g.rng = chance.inner.0;
            append(&mut step, chance.journal.seen_by(viewer));
            append(&mut log, step);
        }
        panic!("{viewer:?} did not reach decision {n}");
    }

    /// The first of `cards` the decision offers, or Stop, or its first choice.
    fn first_of(g: &Game, cards: &[CardId]) -> Choice {
        let legal = g.legal();
        match cards.iter().find(|&&c| legal.contains(&card(c))) {
            Some(&c) => card(c),
            None if legal.contains(&Choice::Stop) => Choice::Stop,
            None => legal[0],
        }
    }

    /// A pair of worlds `viewer` cannot tell apart at its decision `n`: the observations agree
    /// there, and so do the logs; under `plant`, which shows the card the pair hides, the logs
    /// differ.
    fn pair_holds(viewer: Player, worlds: [Game; 2], n: usize, mut choose: impl FnMut(&Game) -> Choice, plant: Plant) {
        let [a, b] = worlds.map(|g| played_to(viewer, g, n, &mut choose));
        assert!(
            a.0 == b.0,
            "the observations differ in {:?}: not a pair the viewer cannot tell apart",
            a.0.first_difference(&b.0)
        );
        assert_eq!(a.1, b.1, "the logs differ where the observations agree");
        let [pa, pb] = worlds.map(|g| with(plant, || played_to(viewer, g, n, &mut choose).1));
        assert_ne!(pa, pb, "the plant {plant:?} shows nothing the pair hides: {pa:?}");
    }

    /// A Reaction declined: P1 holds Moat in one world and not in the other, and lets Witch's
    /// attack through. P0's log does not show the decision.
    #[test]
    fn a_declined_reaction_leaves_no_trace_in_the_other_player_s_log() {
        let w = worlds(&["Witch", "Moat"], id::MOAT, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::WITCH, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
            g.arrange(P1, &[x, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        let mut g = w[0];
        g.play(id::WITCH);
        assert!(g.asks().is_some_and(|(p, _, _)| p == P1), "{:?} {:?}", g.asks(), g.legal());
        pair_holds(P0, w, 1, |g| first_of(g, &[id::WITCH, id::COPPER]), Plant::Choices);
    }

    /// A card kept at Library's question: P0 draws Village on top in one world, and Estate in
    /// the other. P1's log shows three cards drawn in both.
    #[test]
    fn a_card_kept_at_library_s_question_leaves_no_trace_in_the_other_player_s_log() {
        let w = worlds(&["Library", "Village"], id::VILLAGE, id::ESTATE, |g, x, y| {
            let top = [x, id::ESTATE, id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER, y];
            g.arrange(P0, &[id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        pair_holds(P1, w, 0, |g| first_of(g, &[id::LIBRARY, id::COPPER]), Plant::Draws);
    }

    /// Discards beyond the top: P1 discards Copper and Silver in one world, Copper and Gold in
    /// the other, to Militia. P0's log shows two discarded and Copper on top.
    #[test]
    fn discards_beyond_the_top_stay_out_of_the_other_player_s_log() {
        let w = worlds(&["Militia"], id::SILVER, id::GOLD, |g, x, y| {
            g.arrange(P0, &[id::MILITIA, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
            g.arrange(P1, &[x, id::COPPER, id::COPPER, id::COPPER, id::ESTATE], &[y, id::COPPER], &[], &[]);
            g.action_phase();
        });
        let choose = |g: &Game| match g.asks() {
            Some((p, _, _)) if p == P1 && g.s.zones.selected(P1).total() == 0 => card(id::COPPER),
            Some((p, _, _)) if p == P1 => first_of(g, &[id::SILVER, id::GOLD]),
            _ => first_of(g, &[id::MILITIA, id::COPPER]),
        };
        pair_holds(P0, w, 1, choose, Plant::DiscardedTogether);
    }

    /// A card put on the deck: P0 puts Silver back with Artisan in one world and Gold in the
    /// other. P1's log shows one card put on the deck.
    #[test]
    fn a_card_put_on_the_deck_stays_out_of_the_other_player_s_log() {
        let w = worlds(&["Artisan"], id::SILVER, id::GOLD, |g, x, y| {
            let top = [y, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
            g.arrange(P0, &[id::ARTISAN, x, id::COPPER, id::COPPER, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        let choose = |g: &Game| match g.asks() {
            Some((_, a, 0)) if a == Asker::Card(id::ARTISAN) => card(id::SILVER),
            Some((_, a, _)) if a == Asker::Card(id::ARTISAN) => first_of(g, &[id::GOLD, id::SILVER]),
            _ => first_of(g, &[id::ARTISAN]),
        };
        pair_holds(P1, w, 0, choose, Plant::Topdecked);
    }

    /// Harbinger takes an Estate from P0's discard pile with an Estate on top: P1's log names it when
    /// it was the last, because P1 sees the top go, and not when another keeps the top (Q-0004).
    #[test]
    fn the_log_names_a_card_put_on_the_deck_when_the_top_of_the_pile_went() {
        for (under, cards) in [(id::GOLD, vec![id::ESTATE]), (id::ESTATE, vec![])] {
            let mut g = Game::new(&["Harbinger"]);
            g.arrange(P0, &[id::HARBINGER], &[id::COPPER], &[], &[under, id::ESTATE]);
            g.action_phase();
            g.play(id::HARBINGER);
            let mut chance = Watched { inner: LowTop(g.rng), journal: Journal::default() };
            g.s.step(card(id::ESTATE), &mut chance).expect("an Estate is in the pile");
            let put = Entry::Moved { player: P0, verb: Verb::DiscardToDeck, count: 1, cards, top: Some(under) };
            let seen = chance.journal.seen_by(P1);
            assert!(seen.contains(&put), "{put:?} is not in {seen:?}");
        }
    }

    /// Mountain Village takes from P0's discard pile: P1's log names the Estate taken off the top,
    /// and neither a card taken from under it.
    #[test]
    fn the_log_names_a_card_taken_to_hand_when_the_top_of_the_pile_went() {
        for (taken, cards, top) in [(id::ESTATE, vec![id::ESTATE], id::SILVER), (id::SILVER, vec![], id::ESTATE)] {
            let mut g = Game::new(&["Mountain Village"]);
            g.arrange(P0, &[id::MOUNTAIN_VILLAGE], &[id::COPPER], &[], &[id::GOLD, id::SILVER, id::ESTATE]);
            g.action_phase();
            g.play(id::MOUNTAIN_VILLAGE);
            let mut chance = Watched { inner: LowTop(g.rng), journal: Journal::default() };
            g.s.step(card(taken), &mut chance).expect("the card is in the pile");
            let took = Entry::Moved { player: P0, verb: Verb::DiscardToHand, count: 1, cards, top: Some(top) };
            let seen = chance.journal.seen_by(P1);
            assert!(seen.contains(&took), "{took:?} is not in {seen:?}");
        }
    }

    /// Overlord on a Supply Smithy (Q-0007): each log holds Overlord's play, the Smithy's play
    /// from the Supply right after it, and the Smithy's draw, P1's with the count only. The
    /// Smithy is played where it lies and moves no card; the observation counts it in the
    /// turn's plays.
    #[test]
    fn overlord_s_play_of_a_supply_card_leaves_both_plays_and_the_card_s_acts() {
        let mut g = Game::new(&["Overlord", "Smithy", "Village"]);
        g.arrange(P0, &[id::OVERLORD, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        let mut seen = [Vec::new(), Vec::new()];
        for c in [card(id::OVERLORD), card(id::SMITHY)] {
            let mut chance = Watched { inner: LowTop(g.rng), journal: Journal::default() };
            g.s.step(c, &mut chance).unwrap_or_else(|e| panic!("{c:?}: {e:?}"));
            g.rng = chance.inner.0;
            for v in [P0, P1] {
                append(&mut seen[v.index()], chance.journal.seen_by(v));
            }
        }
        assert_eq!(g.s.played_this_turn(g.slot(id::SMITHY)), 1, "the Smithy was played");
        let draw = |cards| Entry::Moved { player: P0, verb: Verb::Draw, count: 3, cards, top: None };
        let overlord = Entry::Played { player: P0, card: id::OVERLORD, how: Play::Entered };
        let smithy = Entry::Played { player: P0, card: id::SMITHY, how: Play::Supply };
        assert_eq!(seen[P1.index()], vec![overlord.clone(), smithy.clone(), draw(vec![])]);
        assert_eq!(seen[P0.index()], vec![overlord, smithy, draw(vec![id::COPPER; 3])]);
    }

    /// Throne Room on Bandit splits four cards of P1's deck in two plays, and the viewer's log
    /// does not keep which play took which: P1's top four are Silver, Copper, Estate, Copper in
    /// one world and Estate, Copper, Silver, Copper in the other, so the Silver is trashed by the
    /// first play in one and by the second in the other. The observations agree afterwards, and
    /// so must the logs. Under `FirstActOrder` the one reads trash then discard, the other
    /// discard then trash.
    #[test]
    fn a_doubled_card_that_splits_hidden_cards_otherwise_reads_the_same_in_the_other_player_s_log() {
        let w = worlds(&["Throne Room", "Bandit"], id::SILVER, id::ESTATE, |g, x, y| {
            let top = [x, id::COPPER, y, id::COPPER];
            g.arrange(P1, &[], &top, &[id::COPPER; 6], &[]);
            g.arrange(
                P0,
                &[id::THRONE_ROOM, id::BANDIT, id::COPPER, id::COPPER, id::COPPER],
                &[id::COPPER; 5],
                &[],
                &[],
            );
            g.action_phase();
        });
        pair_holds(P0, w, 2, |g| first_of(g, &[id::THRONE_ROOM, id::BANDIT, id::COPPER]), Plant::FirstActOrder);
    }

    /// Curse and then Estate on top of P0's discard pile in one world, Estate and then Curse in the
    /// other, both gone from there by the end of the step: P1 saw each on top, and no observation
    /// keeps which came first. P0 discards to Tide Pools at the start of its turn and, with Debt and
    /// so no buy, passes the turn in the same step. Under Throne Room both tops come from Tide Pools
    /// and the Clean-up covers them; without it the second is the Clean-up's, and a shuffle takes
    /// both. The second Curse is the only choice after the first, so the engine takes it.
    #[test]
    fn tops_covered_in_the_step_are_logged_without_their_order() {
        for (first, deck) in [(id::THRONE_ROOM, 8), (id::TIDE_POOLS, 0)] {
            let mut g = Game::with(&["Throne Room", "Tide Pools"], Rules::default(), 17);
            g.arrange(P0, &[id::THRONE_ROOM, id::TIDE_POOLS], &[id::COPPER; 20], &[], &[]);
            g.action_phase();
            g.play(first);
            if first == id::THRONE_ROOM {
                g.step(card(id::TIDE_POOLS));
            }
            g.next_turn();
            g.set_debt(P0, 1);
            g.arrange(P0, &[id::CURSE, id::CURSE, id::ESTATE, id::ESTATE], &[id::COPPER; 8][..deck], &[], &[]);
            g.next_turn();
            let last = |before: &[CardId], c: CardId| {
                let mut g = g;
                before.iter().for_each(|&c| g.step(card(c)));
                let mut chance = Watched { inner: LowTop(g.rng), journal: Journal::default() };
                g.s.step(card(c), &mut chance).expect("legal");
                (g.s.observe(P1), chance.journal.seen_by(P1))
            };
            let worlds = [last(&[], id::CURSE), last(&[id::ESTATE], id::ESTATE)];
            assert!(worlds[0].0 == worlds[1].0, "{first:?}: a pair P1's observation does not tell apart");
            assert_eq!(worlds[0].1, worlds[1].1, "{first:?}");
            let covered = Entry::Covered { player: P0, tops: vec![id::CURSE, id::ESTATE] };
            assert!(worlds[0].1.contains(&covered), "{first:?}: {:?}", worlds[0].1);
        }
    }

    /// P0 discards to a doubled Tide Pools in two steps of its own. The log puts entries of one
    /// verb together across steps, but P1 saw a Curse and then an Estate on top, and keeps both. The
    /// second card of each kind is the only choice after the first, so the engine takes it.
    #[test]
    fn a_top_covered_in_a_later_step_stays_in_the_log() {
        let mut g = Game::with(&["Throne Room", "Tide Pools"], Rules::default(), 17);
        g.arrange(P0, &[id::THRONE_ROOM, id::TIDE_POOLS], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::TIDE_POOLS));
        g.next_turn();
        g.arrange(P0, &[id::CURSE, id::CURSE, id::ESTATE, id::ESTATE, id::GOLD], &[id::COPPER; 8], &[], &[]);
        g.next_turn();
        let mut log = Vec::new();
        for c in [id::CURSE, id::ESTATE] {
            let mut chance = Watched { inner: LowTop(g.rng), journal: Journal::default() };
            g.s.step(card(c), &mut chance).expect("legal");
            append(&mut log, chance.journal.seen_by(P1));
        }
        let discard =
            |top| Entry::Moved { player: P0, verb: Verb::DiscardTogether, count: 2, cards: vec![], top: Some(top) };
        assert_eq!(log, [discard(id::CURSE), discard(id::ESTATE)]);
    }

    /// `viewer`'s log of the steps `g` takes with `choices`, each step's entries kept apart.
    fn steps_seen(mut g: Game, choices: &[Choice], viewer: Player) -> Vec<Vec<Entry>> {
        choices
            .iter()
            .map(|&c| {
                let mut chance = Watched { inner: LowTop(g.rng), journal: Journal::default() };
                g.s.step(c, &mut chance).unwrap_or_else(|e| panic!("{c:?}: {e:?}"));
                g.rng = chance.inner.0;
                chance.journal.seen_by(viewer)
            })
            .collect()
    }

    /// Its owner's log names all of them; the other player's names those that left play.
    #[test]
    fn the_acts_of_a_group_name_each_of_its_cards() {
        let mut g = Game::new(&["Gear", "Crypt"]);
        let group = g.s.free_group(P0);
        let cards = vec![id::GOLD, id::SILVER];
        for (from, back, verb) in [
            (L::Hand(P0), Step::ReturnGroup { group }, Verb::GroupReturn),
            (L::InPlay(P0), Step::StrandGroup { group }, Verb::Stranded),
        ] {
            g.arrange(P0, &[id::SILVER, id::GOLD], &[id::COPPER; 8], &[], &[]);
            let public = from == L::InPlay(P0);
            if public {
                g.arrange(P0, &[], &[id::COPPER; 8], &[], &[]);
                for &c in &cards {
                    g.to_play(P0, c);
                }
            }
            for &c in &cards {
                let k = g.slot(c);
                let own = &mut g.s.zones.own[P0.index()];
                own.selected = own.selected.with(k, 1);
            }
            let named = |g: &Game, st: Step, viewer: Player| match g.log_of(st, viewer).as_slice() {
                [Entry::Moved { verb, count, cards, .. }] => (*verb, *count, cards.clone()),
                other => panic!("{other:?}"),
            };
            let aside = Step::SetAsideSelected { from, group };
            let (put, shown) = if public { (Verb::SetAsidePlayed, cards.clone()) } else { (Verb::GroupAside, vec![]) };
            assert_eq!(named(&g, aside, P0), (put, 2, cards.clone()));
            assert_eq!(named(&g, aside, P1), (put, 2, shown));
            g.run_steps(&[aside]);
            assert_eq!(named(&g, back, P0), (verb, 2, cards.clone()));
            assert_eq!(named(&g, back, P1), (verb, 2, vec![]));
            g.run_steps(&[back]);
        }
    }

    /// Sage under Throne Room passes over an Estate and a Curse, both in the first play or one in
    /// each: the log lists the cards discarded the same.
    #[test]
    fn one_act_lists_its_cards_as_two_acts_do() {
        use crate::frame::Steps;
        let [one, two] = [[id::ESTATE, id::CURSE, id::SILVER, id::GOLD], [id::ESTATE, id::SILVER, id::CURSE, id::GOLD]]
            .map(|top| {
                let mut g = Game::new(&["Sage", "Throne Room"]);
                g.arrange(P0, &[id::THRONE_ROOM, id::SAGE], &top, &[], &[]);
                g.action_phase();
                g.play(id::THRONE_ROOM);
                let mut watched = Watched { inner: g.rng, journal: Journal::default() };
                g.s.step_with(card(id::SAGE), &mut watched, &mut Steps::measuring()).expect("legal");
                let log = watched.journal.seen_by(P1);
                let discarded = log.into_iter().find_map(|e| match e {
                    Entry::Moved { verb: Verb::DiscardAside, cards, .. } => Some(cards),
                    _ => None,
                });
                discarded.expect("two cards passed over")
            });
        assert_eq!((one.len(), &one), (2, &two));
    }

    /// The three steps of the order rule (`sort_moved`): Throne Room on Village, Throne Room on
    /// Bandit, Overlord played as a Supply card. Each step's plays come first in the engine's
    /// order, the moves after them.
    fn order_steps() -> [(&'static str, Vec<Vec<Entry>>); 3] {
        let mut village = Game::new(&["Throne Room", "Village"]);
        village.arrange(
            P0,
            &[id::THRONE_ROOM, id::VILLAGE, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 8],
            &[],
            &[],
        );
        village.action_phase();
        let mut bandit = Game::new(&["Throne Room", "Bandit"]);
        bandit.arrange(P1, &[], &[id::SILVER, id::COPPER, id::ESTATE, id::COPPER], &[id::COPPER; 6], &[]);
        bandit.arrange(
            P0,
            &[id::THRONE_ROOM, id::BANDIT, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 5],
            &[],
            &[],
        );
        bandit.action_phase();
        let mut overlord = Game::new(&["Overlord", "Smithy", "Village"]);
        overlord.arrange(
            P0,
            &[id::OVERLORD, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 8],
            &[],
            &[],
        );
        overlord.action_phase();
        [
            ("Throne Room on Village", steps_seen(village, &[card(id::THRONE_ROOM), card(id::VILLAGE)], P1)),
            ("Throne Room on Bandit", steps_seen(bandit, &[card(id::THRONE_ROOM), card(id::BANDIT)], P1)),
            ("Overlord as Smithy", steps_seen(overlord, &[card(id::OVERLORD), card(id::SMITHY)], P1)),
        ]
    }

    /// Each step's plays come first, in the engine's order, then its moves in `rank`'s order.
    /// Against the log before plays in place were kept, the steps differ only in the new plays
    /// (the Village's and the Bandit's second plays, the Supply Smithy); where a move stood
    /// between two plays it now follows them.
    #[test]
    fn a_step_s_plays_come_first_in_the_engine_s_order_then_its_moves() {
        let played = |card, how| Entry::Played { player: P0, card, how };
        let moved = |player, verb, count, cards: &[CardId], top| Entry::Moved {
            player,
            verb,
            count,
            cards: cards.to_vec(),
            top,
        };
        let [village, bandit, overlord] = order_steps().map(|(_, steps)| steps);
        let throne = vec![played(id::THRONE_ROOM, Play::Entered)];
        assert_eq!(
            village,
            [
                throne.clone(),
                vec![
                    played(id::VILLAGE, Play::Entered),
                    played(id::VILLAGE, Play::Again),
                    moved(P0, Verb::Draw, 2, &[], None)
                ]
            ]
        );
        assert_eq!(
            bandit,
            [
                throne,
                vec![
                    played(id::BANDIT, Play::Entered),
                    played(id::BANDIT, Play::Again),
                    moved(P1, Verb::RevealTop, 4, &[id::COPPER, id::COPPER, id::ESTATE, id::SILVER], None),
                    moved(P1, Verb::Trash, 1, &[id::SILVER], None),
                    moved(P0, Verb::Gain, 2, &[id::GOLD, id::GOLD], Some(id::GOLD)),
                    moved(P1, Verb::DiscardAside, 3, &[id::COPPER, id::COPPER, id::ESTATE], Some(id::COPPER)),
                ]
            ]
        );
        assert_eq!(
            overlord,
            [
                vec![played(id::OVERLORD, Play::Entered)],
                vec![played(id::SMITHY, Play::Supply), moved(P0, Verb::Draw, 3, &[], None)]
            ]
        );
    }

    /// Records a game of the self-check's kingdoms with a journal, and returns its log, each
    /// player's log as it was built while the game ran, and each step's acts.
    fn recorded(seed: u64) -> (GameLog, [Vec<Entry>; 2], Vec<(Option<(Player, Choice)>, Journal)>) {
        let mut pick = Rng::new(seed ^ 0xa9e);
        let kingdom = random_kingdom(&mut pick);
        let (log, live, steps, _) = recorded_in(kingdom, pick, seed);
        (log, live, steps)
    }

    /// `recorded` in a given kingdom, with the names given for a Wishing Well.
    #[allow(clippy::type_complexity)]
    fn recorded_in(
        kingdom: Kingdom,
        mut pick: Rng,
        seed: u64,
    ) -> (GameLog, [Vec<Entry>; 2], Vec<(Option<(Player, Choice)>, Journal)>, Vec<(Player, Choice)>) {
        let mut named = Vec::new();
        let rules = Rules { auto_single: seed % 2 == 0 };
        let mut rng = Rng::new(seed);
        let mut events: Vec<Event> = Vec::new();
        let mut live = [Vec::new(), Vec::new()];
        let mut steps = Vec::new();
        let mut watched =
            Watched { inner: Recorder { inner: &mut rng, events: &mut events }, journal: Journal::default() };
        let mut s = kingdom.start(rules, &mut watched).expect("setup");
        let mut journal = core::mem::take(&mut watched.journal);
        drop(watched);
        for v in [P0, P1] {
            append(&mut live[v.index()], journal.seen_by(v));
        }
        steps.push((None, journal));
        while let Some(d) = s.decision() {
            assert!(s.turn.number < 1_000, "seed {seed}: a game that does not end");
            let c = choose(if seed % 3 == 0 { Agent::Greedy } else { Agent::Uniform }, d, &s.legal(), &mut pick);
            events.push(Event::Choice { actor: d.actor, choice: c });
            if d.kind.asker == Asker::Card(id::WISHING_WELL) {
                named.push((d.actor, c));
            }
            let mut watched =
                Watched { inner: Recorder { inner: &mut rng, events: &mut events }, journal: Journal::default() };
            s.step(c, &mut watched).expect("legal");
            journal = core::mem::take(&mut watched.journal);
            drop(watched);
            for v in [P0, P1] {
                let mut step: Vec<Entry> =
                    shows_choice(d.actor, d.kind.asker, v).then_some(Entry::Chose(c)).into_iter().collect();
                append(&mut step, journal.seen_by(v));
                append(&mut live[v.index()], step);
            }
            steps.push((Some((d.actor, c)), journal));
        }
        (GameLog { kingdom, rules, fallback_seed: seed, events }, live, steps, named)
    }

    /// The card named for a Wishing Well is said aloud: the other player's log holds each name,
    /// and no other choice of the player who gave it.
    #[test]
    fn the_name_for_a_wishing_well_is_in_the_other_players_log() {
        let piles = [
            "Wishing Well",
            "Village",
            "Smithy",
            "Chapel",
            "Market",
            "Moat",
            "Militia",
            "Cellar",
            "Workshop",
            "Gardens",
        ];
        let kingdom = Kingdom::from_names(&piles, &[]).expect("cards setup accepts");
        let mut names = 0;
        for seed in 0..6 {
            let (log, _, _, named) = recorded_in(kingdom.clone(), Rng::new(seed ^ 0xa9e), seed);
            for v in [P0, P1] {
                let theirs: Vec<Choice> = named.iter().filter(|(a, _)| *a != v).map(|&(_, c)| c).collect();
                let seen = log.seen_by(v).expect("replays");
                let chose = seen.entries().iter().filter_map(|e| match *e {
                    Entry::Chose(c) => Some(c),
                    _ => None,
                });
                let own = log.events.iter().filter(|e| matches!(e, Event::Choice { actor, .. } if *actor == v));
                assert_eq!(chose.count(), own.count() + theirs.len(), "seed {seed} {v:?}");
                assert!(theirs.iter().all(|&c| seen.entries().contains(&Entry::Chose(c))), "seed {seed} {v:?}");
                names += theirs.len();
            }
        }
        assert!(names > 0, "no Wishing Well was played");
    }

    /// Obelisk's pile is drawn at setup in front of both players: each log holds that draw.
    #[test]
    fn obelisks_draw_is_in_both_players_logs() {
        let kingdom = Kingdom::from_names(&["Village", "Smithy"], &["Obelisk"]).expect("cards setup accepts");
        let (log, ..) = recorded_in(kingdom, Rng::new(1), 1);
        for v in [P0, P1] {
            let seen = log.seen_by(v).expect("replays");
            let drawn = |e: &&Entry| matches!(e, Entry::Fate { deck: FateDeck::ObeliskPiles, .. });
            assert_eq!(seen.entries().iter().filter(drawn).count(), 1, "{v:?}");
        }
    }

    /// Derived exactly: the log `GameLog::seen_by` replays is the one built while the game ran,
    /// for each player, also with one draw in three left out of the log (the fallback deals the
    /// same cards). And it is no `GameLog`: of the other player's choices only a name said aloud
    /// appears, and this draw of kingdoms has no Wishing Well.
    #[test]
    fn the_log_a_player_sees_is_derived_from_the_game_log_exactly() {
        for seed in 0..30 {
            let (log, live, steps) = recorded(seed);
            let mut n = 0;
            let events = log
                .events
                .iter()
                .map(|&e| match e {
                    Event::Drew { player, .. } => {
                        n += 1;
                        if n % 3 == 0 {
                            Event::Drew { player, card: None }
                        } else {
                            e
                        }
                    }
                    other => other,
                })
                .collect();
            let partial = GameLog { events, ..log.clone() };
            for v in [P0, P1] {
                let seen = log.seen_by(v).expect("replays");
                assert_eq!(seen.viewer(), v);
                assert_eq!(seen.entries(), live[v.index()].as_slice(), "seed {seed} {v:?}");
                assert_eq!(partial.seen_by(v).expect("replays").entries(), seen.entries(), "seed {seed} {v:?}");
                let chose = seen.entries().iter().filter(|e| matches!(e, Entry::Chose(_))).count();
                let own = steps.iter().filter(|(c, _)| c.is_some_and(|(a, _)| a == v)).count();
                assert_eq!(chose, own, "seed {seed} {v:?}: the viewer's choices, and no other");
            }
        }
    }

    /// No loss: of every step, the entries of the viewer's own cards are the ones a viewer who
    /// knew every card would see, and every choice of the viewer is there in order. So the
    /// viewer's log holds each of its own acts in full; with the chance outcomes the viewer saw
    /// (its own draws, in those entries) and its own choices, nothing of its own is missing.
    #[test]
    fn the_log_a_player_sees_holds_each_act_of_its_own_in_full() {
        let (mut own_acts, mut other_hidden) = (0, 0);
        for seed in 0..30 {
            let (_, _, steps) = recorded(seed);
            for (choice, journal) in &steps {
                let all = journal.seen_in_full();
                for v in [P0, P1] {
                    let mine = |e: &&Entry| matches!(e, Entry::Moved { player, .. } if *player == v);
                    let seen = journal.seen_by(v);
                    let (a, b): (Vec<_>, Vec<_>) =
                        (seen.iter().filter(mine).collect(), all.iter().filter(mine).collect());
                    assert_eq!(a, b, "seed {seed} {v:?}: {choice:?}");
                    own_acts += a.len();
                    let theirs = |e: &&Entry| matches!(e, Entry::Moved { player, .. } if *player != v);
                    other_hidden += usize::from(seen.iter().filter(theirs).count() < all.iter().filter(theirs).count())
                        + seen.iter().filter(theirs).zip(all.iter().filter(theirs)).filter(|(x, y)| x != y).count();
                }
            }
        }
        println!("own entries in full: {own_acts}; other player's entries that hide cards: {other_hidden}");
        assert!(own_acts > 10_000 && other_hidden > 1_000);
    }

    /// Every card a player saw on top of a discard pile, and in no act's cards, is in that player's
    /// log: of each step, and of the game, whose entries of one verb are put together across steps.
    #[test]
    fn the_log_keeps_every_top_the_viewer_saw() {
        let tops = |log: &[Entry]| {
            let mut out = Vec::new();
            for e in log {
                match e {
                    Entry::Moved { player, cards, top: Some(t), .. } if !cards.contains(t) => out.push((*player, *t)),
                    Entry::Covered { player, tops } => out.extend(tops.iter().map(|&t| (*player, t))),
                    _ => {}
                }
            }
            out.sort_by_key(|&(p, t)| (p.index(), t));
            out
        };
        let mut covered = 0;
        for seed in 0..30 {
            let (_, live, steps) = recorded(seed);
            for v in [P0, P1] {
                let mut game = Vec::new();
                for (choice, journal) in &steps {
                    let (log, acts) = (journal.seen_by(v), journal.in_order_seen_by(v));
                    assert_eq!(tops(&log), tops(&acts), "seed {seed} {v:?}: {choice:?}");
                    covered += log.iter().filter(|e| matches!(e, Entry::Covered { .. })).count();
                    game.extend(acts);
                }
                assert_eq!(tops(&live[v.index()]), tops(&game), "seed {seed} {v:?}: the whole game");
            }
        }
        assert!(covered > 20, "{covered}");
    }
}
