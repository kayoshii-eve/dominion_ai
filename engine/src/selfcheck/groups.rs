//! The self-check's record of the cards a play sets aside in a group of its own (Archive, Gear,
//! Crypt): how many each play put there, read from the public log, and how many the rules have
//! it give back at each of its owner's turns. Never read from the pending table or the zones,
//! which are compared with it.

use std::collections::BTreeMap;

use crate::decision::Asker;
use crate::frame::{Frame, Started};
use crate::ids::{id, CardId, Player};
use crate::state::{Life, State};
use crate::turn::Phase;
use crate::view::{Entry, Verb};
use crate::zones::Loc;

pub(super) const CARDS: [CardId; 3] = [id::ARCHIVE, id::GEAR, id::CRYPT];

#[derive(Clone, Copy, Debug)]
struct Group {
    card: CardId,
    placed: u16,
    /// The cards the rules have given back: an Archive one at once, and at each start of its
    /// owner's turn Gear all of them, the others one.
    taken: u16,
}

impl Group {
    fn left(&self) -> u16 {
        self.placed.saturating_sub(self.taken)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct GroupRecord {
    groups: [Vec<Group>; Player::COUNT],
    /// The latest play of each player when it is of one of the cards, and its group once it has
    /// one.
    play: [Option<(CardId, Option<usize>)>; Player::COUNT],
    /// Turns that have started and whose start-of-turn window has not closed.
    starting: Vec<Player>,
}

impl GroupRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<GroupRecord> {
        CARDS.iter().any(|&c| s.slot_of(c).is_some()).then(GroupRecord::default)
    }

    /// The first difference after a step to `s`: `log` its acts in order, `started` the turns
    /// that started in it.
    pub(super) fn differs(&mut self, s: &State, log: &[Entry], started: &[Started]) -> Option<String> {
        for e in log {
            self.read(e);
        }
        for t in started {
            let wrong = self.started(s, t);
            if wrong.is_some() {
                return wrong;
            }
            self.starting.push(t.player);
        }
        let asker = s.decision().map(|d| d.kind.asker);
        // In a start-of-turn window the groups give their cards one by one, and an Archive's
        // first card goes by a decision of its own.
        if (asker.is_some() && s.turn.phase == Phase::Start) || asker == Some(Asker::Card(id::ARCHIVE)) {
            return None;
        }
        for p in std::mem::take(&mut self.starting) {
            for g in &mut self.groups[p.index()] {
                g.taken += if g.card == id::GEAR { g.left() } else { g.left().min(1) };
            }
        }
        [Player::P0, Player::P1].into_iter().find_map(|p| self.zones_differ(s, p))
    }

    fn read(&mut self, e: &Entry) {
        match *e {
            Entry::Played { player, card, .. } => {
                self.play[player.index()] = CARDS.contains(&card).then_some((card, None));
            }
            Entry::Moved { player, verb: Verb::GroupAside | Verb::SetAsidePlayed, count, .. } if count > 0 => {
                let groups = &mut self.groups[player.index()];
                let Some((card, group)) = &mut self.play[player.index()] else { return };
                let i = *group.get_or_insert_with(|| {
                    groups.push(Group { card: *card, placed: 0, taken: u16::from(*card == id::ARCHIVE) });
                    groups.len() - 1
                });
                groups[i].placed += count;
            }
            // The play has lost its later effect: its group stays aside for good.
            Entry::Moved { player, verb: Verb::Stranded, .. } => {
                if let Some((_, Some(i))) = self.play[player.index()] {
                    self.groups[player.index()][i].taken = self.groups[player.index()][i].placed;
                }
            }
            _ => {}
        }
    }

    /// At the start of a turn the table holds one effect for each group of its player that holds
    /// a card, and the card that owes it is in play.
    fn started(&self, s: &State, t: &Started) -> Option<String> {
        let p = t.player;
        let mut owed = BTreeMap::new();
        for g in self.groups[p.index()].iter().filter(|g| g.left() > 0) {
            *owed.entry(g.card).or_insert(0) += 1;
        }
        let mut held = BTreeMap::new();
        for e in t.pending.entries() {
            if let (true, Some(Frame::Card(f))) = (e.player == p && e.policy.life == Life::NextStart, e.frame) {
                if CARDS.contains(&f.card_id()) {
                    *held.entry(f.card_id()).or_insert(0) += i32::from(e.count);
                }
            }
        }
        if held != owed {
            return Some(format!("{p:?} started a turn with {held:?} to come, {owed:?} owed by its groups"));
        }
        let in_play = &t.in_play[p.index()];
        let gone = owed.keys().find(|&&c| s.slot_of(c).is_none_or(|k| in_play.get(k) == 0));
        gone.map(|c| format!("{p:?}'s {} holds cards and is not in play", c.name()))
    }

    fn zones_differ(&self, s: &State, p: Player) -> Option<String> {
        let mut there = BTreeMap::new();
        for w in s.zones.waiting.as_slice().iter().filter(|w| w.group.owner() == p && !w.group.is_haven()) {
            *there.entry(w.group).or_insert(0u16) += 1;
        }
        let mut there: Vec<u16> = there.into_values().collect();
        let mut owed: Vec<u16> = self.groups[p.index()].iter().map(Group::left).filter(|&n| n > 0).collect();
        there.sort_unstable();
        owed.sort_unstable();
        (there != owed).then(|| {
            let cards: u16 = self.groups[p.index()].iter().map(Group::left).sum();
            format!(
                "{p:?}'s groups hold {there:?} cards, {owed:?} ({cards}) by the plays; hand {}",
                s.size(Loc::Hand(p))
            )
        })
    }
}
