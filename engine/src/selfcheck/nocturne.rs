//! What the Nocturne cards that play in every phase owe and count, taken from the choices and the
//! public log and compared with what the step left (`docs/rules/cards/nocturne.md`): the Boons
//! turned over and received, Idol's side, Fool's three, Pixie's two, the hand after Cursed
//! Village, Tragic Hero's eight, and Shepherd's two cards for each one discarded.

use super::{prosperity::mates, reckless_pile, Entry, Verb};
use crate::chance::FateDeck;
use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, info, CardId, Player, StateCard, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::zones::Loc;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct NocturneRecord {
    /// Druid's three, whose receipts are `DruidRecord`'s.
    three: Option<[CardId; 3]>,
    /// Boons to be turned over and received from the deck, and those the log has shown.
    turned: [u32; 2],
    received: [u32; 2],
    /// The Boons of the play counted last, taken back when a Way is used instead.
    last: [u32; 2],
    idols: u32,
    lost: Option<Player>,
    /// A Cursed Village or a Tragic Hero played, until the next decision of the turn.
    village: Option<Player>,
    hero: Option<Player>,
    /// Cards that left its player's hand since the Tragic Hero was trashed, for a Market Square.
    reacted: u16,
    /// Cards Shepherd's discards owe in the step in progress.
    shepherd: Option<(Player, u32)>,
    wrong: Option<&'static str>,
    /// The Tragic Heroes and Pixies of a Reckless pile that trashed themselves.
    pub(super) reckless_gone: u64,
}

const CARDS: [CardId; 8] =
    [id::BARD, id::IDOL, id::PIXIE, id::FOOL, id::CURSED_VILLAGE, id::TRAGIC_HERO, id::SHEPHERD, id::LOST_IN_THE_WOODS];

impl NocturneRecord {
    pub(super) fn of(s: &State) -> Option<NocturneRecord> {
        CARDS.iter().any(|&c| s.slot_of(c).is_some()).then(|| NocturneRecord {
            three: s.fate.druid.map(|three| three.map(|b| b.id())),
            ..NocturneRecord::default()
        })
    }

    /// The Tragic Heroes and Pixies each player trashed, which no choice of the trash names.
    pub(super) fn trashes(&mut self, before: &State, log: &[Entry]) -> [u64; 2] {
        let mut by = [0; 2];
        for e in log {
            if let Entry::Moved { player, verb: Verb::TrashThis, count, cards, .. } = e {
                let own = [id::TRAGIC_HERO, id::PIXIE].into_iter().find(|c| cards.contains(c));
                if let Some(own) = own {
                    by[player.index()] += u64::from(*count);
                    self.reckless_gone += u64::from(reckless_pile(before) == Some(own));
                }
            }
        }
        by
    }

    /// A choice made in `s`; `None` for one the run loop made inside a step.
    pub(super) fn see(&mut self, s: Option<&State>, d: Decision, c: Choice) {
        let p = d.subject;
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 2, Choice::Card(_)) => {
                self.turned[0] -= std::mem::take(&mut self.last[0]);
                self.received[0] -= std::mem::take(&mut self.last[1]);
                (self.village, self.hero) = (None, None);
            }
            (Asker::Card(id::LOST_IN_THE_WOODS), _, Choice::Card(_)) => {
                self.turned[0] += 1;
                self.received[0] += 1;
            }
            (Asker::Card(id::TRAGIC_HERO), _, _) => {
                if s.is_some_and(|s| s.size(Loc::Hand(p)) + self.reacted < 8) {
                    self.wrong = Some("Tragic Hero gained with fewer than eight cards");
                }
                self.hero = None;
            }
            (Asker::Card(id::SHEPHERD), _, _) => {
                if let Some(s) = s {
                    let n = u32::from(s.selected_count(p)) + u32::from(c != Choice::Stop);
                    self.shepherd = Some((p, 2 * n));
                }
            }
            _ => {}
        }
    }

    /// The first difference after the step from `before` to `s`, whose public log is `log`.
    pub(super) fn differs(&mut self, before: &State, s: &State, d: Decision, log: &[Entry]) -> Option<String> {
        if s.turn.number != before.turn.number {
            self.idols = 0;
        }
        let pixie = matches!(d.kind.asker, Asker::Card(id::PIXIE));
        for e in log {
            match e {
                Entry::Played { player, card, .. } => {
                    let times = 1 + u32::from(reckless_pile(before) == Some(*card));
                    let (turned, received) = match *card {
                        id::BARD => (times, times),
                        id::PIXIE => (times, 0),
                        id::FOOL if self.lost != Some(*player) => (3, 3),
                        id::IDOL => {
                            self.idols += 1;
                            let odd = u32::from(self.idols % 2 == 1) * times;
                            (odd, odd)
                        }
                        _ => (0, 0),
                    };
                    // Another play before the next check may draw: the two hands are then not read.
                    (self.village, self.hero) = (None, None);
                    self.turned[0] += turned;
                    self.received[0] += received;
                    self.last = [turned, received];
                    if *card == id::CURSED_VILLAGE {
                        self.village = Some(*player);
                    }
                    if *card == id::TRAGIC_HERO {
                        self.reacted = 0;
                        self.hero = Some(*player);
                    }
                }
                Entry::Moved { verb: Verb::Trash | Verb::TrashThis, cards, .. }
                    if pixie && cards.contains(&id::PIXIE) =>
                {
                    self.received[0] += 2;
                }
                Entry::Moved { player, verb: Verb::Discard, count, .. } if self.hero == Some(*player) => {
                    self.reacted += count;
                }
                Entry::State { player, state: StateCard::LostInTheWoods, taken } => {
                    self.lost = taken.then_some(*player);
                }
                Entry::Fate { deck: FateDeck::Boons, .. } => self.turned[1] += 1,
                Entry::Received { fate, .. } if info(*fate).types.has(Types::BOON) => {
                    self.received[1] += u32::from(self.three.is_none_or(|three| !three.contains(fate)));
                }
                _ => {}
            }
        }
        if let Some(wrong) = self.wrong {
            return Some(wrong.to_string());
        }
        if let Some((p, owed)) = self.shepherd {
            if s.selected_count(p) == 0 {
                self.shepherd = None;
                let drawn: u32 = log
                    .iter()
                    .filter_map(|e| match e {
                        Entry::Moved { player, verb: Verb::Draw, count, .. } if *player == p => Some(u32::from(*count)),
                        _ => None,
                    })
                    .sum();
                let spent = s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)) == 0;
                // A First Mate that leaves the stack in the step draws up to six after it.
                let drew_up = drawn > owed && mates(s) < mates(before) && (spent || s.size(Loc::Hand(p)) == 6);
                let right = drawn == owed || drawn < owed && spent || drew_up;
                if !right && s.turn.number == before.turn.number {
                    return Some(format!("Shepherd drew {drawn}, {owed} owed by its discards"));
                }
            }
        }
        let asks = s.decision().map(|d| (d.kind.asker, d.kind.step));
        if !matches!(asks, None | Some((Asker::Turn(Phase::Action | Phase::Treasure | Phase::Buy | Phase::Night), 0))) {
            return None;
        }
        self.last = [0; 2];
        if self.turned[0] != self.turned[1] || self.received[0] != self.received[1] {
            return Some(format!("Boons turned over (owed, shown) {:?} and received {:?}", self.turned, self.received));
        }
        let same_turn = s.turn.number == before.turn.number && s.result.is_none();
        if let Some(p) = self.village.take().filter(|_| same_turn) {
            if s.size(Loc::Hand(p)) < 6 && s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)) > 0 {
                return Some(format!("{} cards in hand after Cursed Village", s.size(Loc::Hand(p))));
            }
        }
        let treasure = [id::COPPER, id::SILVER, id::GOLD]
            .iter()
            .any(|&c| s.slot_of(c).is_some_and(|k| s.count(Loc::Supply, k) > 0));
        if let Some(p) = self.hero.take().filter(|_| same_turn && treasure) {
            if s.size(Loc::Hand(p)) >= 8 {
                return Some(format!("Tragic Hero gained nothing with {} cards in hand", s.size(Loc::Hand(p))));
            }
        }
        None
    }
}
