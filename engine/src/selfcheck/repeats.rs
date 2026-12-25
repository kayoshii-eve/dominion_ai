//! Which plays a card in play repeated, and when such a card leaves play, read from the choices and the
//! public log: the plays it repeated then lose what they set up for a later turn
//! (`docs/rules/cards/seaside.md`, 場を離れた Duration). The records of later effects each keep one.
//! Of the engine's zones it asks only whether a record is still in play.

use crate::card::Me;
use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, CardId, Player};
use crate::state::State;
use crate::view::{Entry, Play, Verb};
use crate::zones::PlayRef;

#[derive(Clone, Copy, Debug)]
struct Pick {
    player: Player,
    card: CardId,
    /// The card that plays it again. `None`: one that is not in play, whose repeats are lost at once.
    by: Option<PlayRef>,
    left: u8,
    /// The first play has shown.
    entered: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Repeats {
    picks: Vec<Pick>,
    /// The cards Specialists picked and have not yet asked about, the latest last.
    once: Vec<CardId>,
    /// The cards in play that have picked one, and those Clean-up has discarded since: a Duration may
    /// last for several turns (Archive), and its repeater with it.
    hosts: Vec<(Player, CardId, PlayRef)>,
    /// The latest act put a Royal Carriage, or an Estate that may be one, into play: a play again right
    /// after it is its own.
    called: bool,
}

/// What an act says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Told {
    Nothing,
    /// A play that this card in play repeated.
    Repeated(PlayRef),
    /// These have left play.
    Gone(Vec<PlayRef>),
}

impl Repeats {
    /// A choice, the run loop's own too, `play` the play whose card asked it.
    pub(super) fn see(&mut self, play: Option<Me>, d: Decision, c: Choice) {
        let Asker::Card(by) = d.kind.asker else { return };
        let (card, times, entered) = match (by, d.kind.step, c) {
            (id::THRONE_ROOM | id::CROWN | id::PROCESSION, 0, Choice::Card(card)) => (card, 2, false),
            (id::KINGS_COURT | id::KINGS_CACHE, 0, Choice::Card(card)) => (card, 3, false),
            (id::TIARA, 2, Choice::Card(card)) => (card, 2, false),
            (id::SPECIALIST, 0, Choice::Card(card)) => return self.once.push(card),
            (id::SPECIALIST, 2, Choice::Mode(m)) => match self.once.pop().filter(|_| m == 0) {
                Some(card) => (card, 1, true),
                None => return,
            },
            _ => return,
        };
        let host = play.and_then(Me::in_play);
        self.picks.push(Pick { player: d.subject, card, by: host, left: times, entered });
        if let Some(host) = host {
            // An old card's handle can come round again.
            self.hosts.retain(|h| h.2 != host);
            self.hosts.push((d.subject, by, host));
        }
    }

    /// The next act of the log of a step that ended in `s`.
    pub(super) fn read(&mut self, s: &State, e: &Entry) -> Told {
        let called = std::mem::take(&mut self.called);
        match e {
            Entry::Played { player, card, how } => {
                self.called = *how == Play::Entered && [id::ROYAL_CARRIAGE, id::ESTATE].contains(card);
                let again = *how == Play::Again;
                if called && again {
                    return Told::Nothing;
                }
                let of = |k: &Pick| (k.player, k.card) == (*player, *card) && k.left > 0 && (again || !k.entered);
                let Some(k) = self.picks.iter_mut().rev().find(|k| of(k)) else { return Told::Nothing };
                k.left -= 1;
                k.entered = true;
                match k.by.filter(|_| again) {
                    Some(by) => Told::Repeated(by),
                    None => Told::Nothing,
                }
            }
            Entry::Moved {
                player,
                verb: Verb::TrashThis | Verb::TrashTogether | Verb::LeavePlay | Verb::SetAsidePlayed,
                cards,
                ..
            } => {
                let left = |&(p, c, r): &(Player, CardId, PlayRef)| {
                    p == *player && cards.contains(&c) && s.zones.find(r).is_none()
                };
                let gone: Vec<PlayRef> = self.hosts.iter().filter(|h| left(h)).map(|h| h.2).collect();
                self.hosts.retain(|h| !gone.contains(&h.2));
                if gone.is_empty() {
                    Told::Nothing
                } else {
                    Told::Gone(gone)
                }
            }
            _ => Told::Nothing,
        }
    }

    /// A turn starts: the plays of the one before are over. What they repeated may last.
    pub(super) fn turn_started(&mut self) {
        self.picks.clear();
        self.once.clear();
    }

    /// Whether a game of `s` has a card that repeats one and a way for it to leave play, so that the log
    /// must hold the moves.
    pub(super) fn reads_moves(s: &State) -> bool {
        let has = |cards: &[CardId]| cards.iter().any(|&c| s.slot_of(c).is_some());
        let repeats = [id::THRONE_ROOM, id::CROWN, id::KINGS_COURT, id::KINGS_CACHE, id::SPECIALIST, id::TIARA];
        let ways = [id::WAY_OF_THE_HORSE, id::WAY_OF_THE_BUTTERFLY];
        let sent = ways.iter().any(|w| s.landscapes.ids.as_slice().contains(w));
        has(&repeats) && (sent || has(&[id::PROCESSION, id::CRYPT]))
    }
}
