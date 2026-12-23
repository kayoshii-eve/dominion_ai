//! The self-check's record of the cards a play sets aside in a group of its own (Archive, Gear,
//! Crypt): how many each play put there, read from the public log, and how many the rules have
//! it give back at each of its owner's turns. Never read from the pending table or the zones,
//! which are compared with it.

use std::collections::BTreeMap;

use crate::decision::Asker;
use crate::frame::Started;
use crate::ids::{id, info, CardId, Player, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Play, Verb};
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

#[derive(Clone, Copy, Debug)]
struct Latest {
    card: CardId,
    /// The group it set aside last.
    group: Option<usize>,
    /// An Archive's group from its first card aside to the first one back. A play that follows the
    /// instructions twice (Reckless) has two; Gear and Crypt fill each with one act.
    open: bool,
    /// The play put the card into play. A card played again by a Throne Room that is not in play
    /// loses its later effect, though it stays in play itself.
    entered: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct GroupRecord {
    groups: [Vec<Group>; Player::COUNT],
    /// The latest play of each player when it is of one of the cards.
    play: [Option<Latest>; Player::COUNT],
    reckless: Option<CardId>,
    /// Cards of the Reckless pile that a Crypt took from play: they do not go back to the pile.
    pub(super) reckless_gone: u64,
    /// Turns that have started and whose start-of-turn window has not closed.
    starting: Vec<Player>,
}

impl GroupRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<GroupRecord> {
        let record = || GroupRecord { reckless: super::reckless_pile(s), ..GroupRecord::default() };
        CARDS.iter().any(|&c| s.slot_of(c).is_some()).then(record)
    }

    /// The first difference after a step to `s`: `log` its acts in order, `started` the turns
    /// that started in it.
    pub(super) fn differs(&mut self, s: &State, log: &[Entry], started: &[Started]) -> Option<String> {
        for e in log {
            if let Some(wrong) = self.read(s, e) {
                return Some(wrong);
            }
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

    /// Reads one act. The first of them that sets aside what its card may not: more than three cards
    /// (Archive) or two (Gear), or a card in play that is no Treasure or is a Duration (Crypt); or
    /// that a play which put its card into play lost its group with the card still there.
    fn read(&mut self, s: &State, e: &Entry) -> Option<String> {
        match *e {
            Entry::Played { player, card, how } => {
                let latest = Latest { card, group: None, open: false, entered: how == Play::Entered };
                self.play[player.index()] = CARDS.contains(&card).then_some(latest);
            }
            Entry::Moved { player, verb: Verb::GroupAside | Verb::SetAsidePlayed, count, ref cards, .. }
                if count > 0 =>
            {
                let groups = &mut self.groups[player.index()];
                let play = self.play[player.index()].as_mut()?;
                let archive = play.card == id::ARCHIVE;
                let i = match play.group.filter(|_| play.open) {
                    Some(i) => i,
                    None => {
                        groups.push(Group { card: play.card, placed: 0, taken: u16::from(archive) });
                        groups.len() - 1
                    }
                };
                (play.group, play.open) = (Some(i), archive);
                groups[i].placed += count;
                let name = play.card.name();
                let most =
                    [(id::ARCHIVE, 3), (id::GEAR, 2)].iter().find(|m| m.0 == play.card).map_or(u16::MAX, |m| m.1);
                if groups[i].placed > most {
                    return Some(format!("a play of {name} set aside {} cards", groups[i].placed));
                }
                let types = |c: &CardId| info(*c).types;
                let wrong = |c: &&CardId| !types(c).has(Types::TREASURE) || types(c).has(Types::DURATION);
                if play.card == id::CRYPT {
                    self.reckless_gone += cards.iter().filter(|&&c| Some(c) == self.reckless).count() as u64;
                }
                if let Some(c) = cards.iter().find(wrong).filter(|_| play.card == id::CRYPT) {
                    return Some(format!("a Crypt took {} from play", c.name()));
                }
            }
            Entry::Moved { player, verb: Verb::GroupReturn, .. } => {
                if let Some(play) = &mut self.play[player.index()] {
                    play.open = false;
                }
            }
            // The play has lost its later effect: its group stays aside for good.
            Entry::Moved { player, verb: Verb::Stranded, .. } => {
                if let Some(Latest { card, group: Some(i), entered, .. }) = self.play[player.index()] {
                    if entered && s.slot_of(card).is_some_and(|k| s.count(Loc::InPlay(player), k) > 0) {
                        return Some(format!("{}'s group lost its effect with the card in play", card.name()));
                    }
                    self.groups[player.index()][i].taken = self.groups[player.index()][i].placed;
                }
            }
            _ => {}
        }
        None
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
        for e in t.pending.groups().iter().filter(|e| e.group.owner() == p && !e.done) {
            *held.entry(s.id(e.card)).or_insert(0) += 1;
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
