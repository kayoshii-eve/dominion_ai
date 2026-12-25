//! The self-check's record of the cards that lie apart: the Island and Native Village mats, the
//! cards Haven holds, and the pairs Treasure Map trashes. Kept from the choices and from the
//! public log, never read from the zones, which it is compared with after every step.

use std::collections::BTreeMap;

use super::repeats::{Repeats, Told};
use super::TrashRecord;
use crate::card::Me;
use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, CardId, Player, Slot};
use crate::state::{Life, State};
use crate::turn::TurnKind;
use crate::view::{Entry, Verb};
use crate::zones::{Group, Loc, PlayRef};

/// Games whose kingdom had one of the four cards, and what their plays did, counted by
/// `MatRecord`. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mats {
    pub games: u64,
    /// Islands that moved to a mat from play, and cards put there from a hand.
    pub islands: u64,
    pub put: u64,
    /// Cards put on a Native Village mat, and taken from one.
    pub hidden: u64,
    pub taken: u64,
    /// Cards Havens set aside, and returned.
    pub held: u64,
    pub returned: u64,
    /// Of those set aside, the ones left when their games ended with no effect to return them.
    pub stranded: u64,
    /// Treasure Maps that trashed themselves and a copy, those that found no copy, and the Golds.
    pub pairs: u64,
    pub alone: u64,
    pub golds: u64,
}

impl Mats {
    pub(super) fn absorb(&mut self, later: &Mats) {
        let Mats { games, islands, put, hidden, taken, held, returned, stranded, pairs, alone, golds } = *later;
        self.games += games;
        self.islands += islands;
        self.put += put;
        self.hidden += hidden;
        self.taken += taken;
        self.held += held;
        self.returned += returned;
        self.stranded += stranded;
        self.pairs += pairs;
        self.alone += alone;
        self.golds += golds;
    }
}

type Cards = BTreeMap<CardId, i32>;

/// The decisions the record reads: a card's pause by its position in the card's frame list.
const PUT: Asker = Asker::Card(id::ISLAND);
const MAT: Asker = Asker::Card(id::NATIVE_VILLAGE);
const HOLD: Asker = Asker::Card(id::HAVEN);
const RETURN: u8 = 2;

/// Where a run of a Treasure Map's acts stands in the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Run {
    #[default]
    Out,
    /// The map trashed itself.
    This,
    /// And then a copy: Golds follow, as many as four and the pile allow.
    Both { golds: u8 },
    /// A copy alone, by a play whose map had gone or was never in play.
    Copy,
}

#[derive(Clone, Debug, Default)]
pub(super) struct MatRecord {
    pub(super) counts: Mats,
    /// The cards a Way sent from play back to their pile in the step: they left play under the
    /// same verb as an Island does for its mat.
    sent: Vec<(Player, CardId)>,
    island: [Cards; Player::COUNT],
    village: [Cards; Player::COUNT],
    /// Every card Havens set aside and did not return, whether an effect returns it or none.
    haven: [Cards; Player::COUNT],
    /// The most of them that may have none: a Throne Room, King's Court, Crown or Specialist that is not in play
    /// itself picked a Haven, and the effects after the first play's are lost (Q-0020); two cards a
    /// play when Reckless.
    may_strand: [i32; Player::COUNT],
    /// The cards the turn's Havens set aside in plays a card in play repeated, by that card, and those
    /// of them whose repeating card has left play: they lie with none once the turn ends.
    held_by: [Vec<(PlayRef, CardId)>; Player::COUNT],
    to_strand: [Vec<CardId>; Player::COUNT],
    /// The latest play is one that this card repeated. One for each player, who reads a log of their own.
    latest_by: [Option<PlayRef>; Player::COUNT],
    repeats: [Repeats; Player::COUNT],
    /// Cards of Havens that no effect returned after the last step.
    lying: [i32; Player::COUNT],
    /// The cards the latest play set aside as a group (Archive, Gear, Crypt) and still holds.
    group: [Cards; Player::COUNT],
    /// The cards of groups that no effect returns: they lie beside those of Havens.
    lost: [Cards; Player::COUNT],
    /// How far the Treasure Map play in progress has got: a decision may come between its two
    /// trashes and between its Golds (a window where Debt can be paid off beside Tomb).
    run: Run,
    /// The choices of the step in progress.
    chosen: Vec<(Asker, u8, Player, Choice)>,
    /// Reckless cards that moved themselves out of play, to a mat or the trash.
    pub(super) reckless_gone: u64,
}

fn add(cards: &mut Cards, c: CardId, n: i32) {
    let left = cards.entry(c).or_default();
    *left += n;
    if *left == 0 {
        cards.remove(&c);
    }
}

impl MatRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<MatRecord> {
        let has = [id::ISLAND, id::NATIVE_VILLAGE, id::HAVEN, id::TREASURE_MAP].iter().any(|&c| s.slot_of(c).is_some());
        has.then(|| MatRecord { counts: Mats { games: 1, ..Mats::default() }, ..MatRecord::default() })
    }

    /// A Way sent a card of `p` of kind `card` from play back to its pile.
    pub(super) fn sent_back(&mut self, s: &State, p: Player, card: Slot) {
        self.sent.push((p, s.id(card)));
    }

    /// `play`: the play whose instructions asked `d`.
    pub(super) fn see(&mut self, play: Option<Me>, d: Decision, c: Choice) {
        self.repeats.iter_mut().for_each(|r| r.see(play, d, c));
        let in_place = play.is_some_and(|me| me.in_play().is_none());
        let again = match d.kind.asker {
            Asker::Card(id::THRONE_ROOM | id::CROWN | id::SPECIALIST) => 1,
            Asker::Card(id::KINGS_COURT) => 2,
            _ => 0,
        };
        if in_place && c == Choice::Card(id::HAVEN) {
            self.may_strand[d.subject.index()] += 2 * again;
        }
        if [PUT, MAT, HOLD].contains(&d.kind.asker) {
            self.chosen.push((d.kind.asker, d.kind.step, d.subject, c));
        }
    }

    /// The first difference after the step from `before` to `s`. `logs`: what each player saw of
    /// the step's acts, in order. `causes`: `Beside`'s, of each act.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        logs: &[Vec<Entry>; Player::COUNT],
        causes: &[Option<CardId>],
        reckless: Option<CardId>,
        trashes: &mut TrashRecord,
    ) -> Option<String> {
        let chosen = std::mem::take(&mut self.chosen);
        for p in [Player::P0, Player::P1] {
            let wrong = self.moved(before, s, p, logs, &chosen);
            if wrong.is_some() {
                return wrong;
            }
        }
        // A Reserve card leaves play for the Tavern mat under the same verb, and may be called back.
        let gone = |e: &&Entry| {
            left_play(e).is_some_and(|c| Some(c) == reckless && [id::ISLAND, id::TREASURE_MAP].contains(&c))
        };
        // Those a Way sent back are the trait record's to count.
        let sent = std::mem::take(&mut self.sent);
        let sent = sent.iter().filter(|&&(_, c)| Some(c) == reckless && [id::ISLAND, id::TREASURE_MAP].contains(&c));
        self.reckless_gone += (logs[0].iter().filter(gone).count() - sent.count()) as u64;
        let resolved = s.decision().is_none_or(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        self.maps(before, &logs[0], causes, resolved, trashes)
    }

    /// `p`'s mats and Havens: the other player's log holds as many moves as the choices asked for,
    /// the cards are those chosen (Island, Haven) or those `p` saw go (Native Village), and the
    /// zones hold just them.
    fn moved(
        &mut self,
        before: &State,
        s: &State,
        p: Player,
        logs: &[Vec<Entry>; Player::COUNT],
        chosen: &[(Asker, u8, Player, Choice)],
    ) -> Option<String> {
        let at = p.index();
        let public = |v: Verb| {
            let of = logs[p.other().index()].iter();
            of.map(|e| match e {
                Entry::Moved { player, verb, count, .. } if (*player, *verb) == (p, v) => usize::from(*count),
                _ => 0,
            })
            .sum::<usize>()
        };
        let picks = |by: Asker, step: u8| {
            let of = chosen.iter().filter(move |&&(a, n, q, _)| (a, n, q) == (by, step, p));
            of.filter_map(|&(.., c)| if let Choice::Card(c) = c { Some(c) } else { None })
        };
        let modes = |m: u8| chosen.iter().filter(|&&(a, _, q, c)| (a, q, c) == (MAT, p, Choice::Mode(m))).count();
        for (verb, asked) in [
            (Verb::ToMat, picks(PUT, 0).count()),
            (Verb::SetAsideDown, picks(HOLD, 0).count()),
            (Verb::Return, picks(HOLD, RETURN).count()),
        ] {
            if public(verb) != asked {
                return Some(format!(
                    "{p:?}: the log shows {} cards moved by {verb:?}, the choices {asked}",
                    public(verb)
                ));
            }
        }
        for c in picks(PUT, 0) {
            add(&mut self.island[at], c, 1);
            self.counts.put += 1;
        }
        let left = logs[at].iter().filter(|e| player_of(e) == Some(p) && left_play(e) == Some(id::ISLAND));
        for _ in left.skip(self.sent.iter().filter(|&&of| of == (p, id::ISLAND)).count()) {
            add(&mut self.island[at], id::ISLAND, 1);
            self.counts.islands += 1;
        }
        for c in picks(HOLD, 0) {
            add(&mut self.haven[at], c, 1);
            self.counts.held += 1;
        }
        for c in picks(HOLD, RETURN) {
            add(&mut self.haven[at], c, -1);
            self.counts.returned += 1;
        }
        let mut puts = 0;
        for e in &logs[at] {
            match self.repeats[at].read(s, e) {
                Told::Repeated(by) => self.latest_by[at] = Some(by),
                Told::Gone(hosts) => {
                    let (gone, stay) =
                        std::mem::take(&mut self.held_by[at]).into_iter().partition(|h| hosts.contains(&h.0));
                    let gone: Vec<(PlayRef, CardId)> = gone;
                    self.held_by[at] = stay;
                    self.may_strand[at] += gone.len() as i32;
                    self.to_strand[at].extend(gone.iter().map(|h| h.1));
                }
                Told::Nothing if matches!(e, Entry::Played { .. }) => self.latest_by[at] = None,
                Told::Nothing => {}
            }
            match e {
                Entry::Moved { player, verb: Verb::SetAsideDown, cards, .. } if *player == p => {
                    if let Some(by) = self.latest_by[at] {
                        self.held_by[at].extend(cards.iter().map(|&c| (by, c)));
                    }
                }
                Entry::Moved { player, verb: Verb::TopToVillage, cards, .. } if *player == p => {
                    puts += cards.len();
                    self.counts.hidden += cards.len() as u64;
                    cards.iter().for_each(|&c| add(&mut self.village[at], c, 1));
                }
                Entry::Played { player, .. } if *player == p => self.group[at].clear(),
                Entry::Moved { player, verb: Verb::GroupAside | Verb::SetAsidePlayed, cards, .. } if *player == p => {
                    cards.iter().for_each(|&c| add(&mut self.group[at], c, 1));
                }
                Entry::Moved { player, verb: Verb::GroupReturn, cards, .. } if *player == p => {
                    for &c in cards.iter().filter(|&c| self.group[at].contains_key(c)).collect::<Vec<_>>() {
                        add(&mut self.group[at], c, -1);
                    }
                }
                Entry::Moved { player, verb: Verb::Stranded, cards, .. } if *player == p => {
                    self.group[at].clear();
                    for &c in cards {
                        match self.to_strand[at].iter().position(|&of| of == c) {
                            Some(i) => drop(self.to_strand[at].swap_remove(i)),
                            None => add(&mut self.lost[at], c, 1),
                        }
                    }
                }
                Entry::Moved { player, verb: Verb::VillageToHand, cards, .. } if *player == p => {
                    self.counts.taken += cards.len() as u64;
                    cards.iter().for_each(|&c| add(&mut self.village[at], c, -1));
                    if modes(1) == 0 || !self.village[at].is_empty() {
                        return Some(format!("{p:?} took {cards:?} from the mat and left {:?}", self.village[at]));
                    }
                }
                _ => {}
            }
        }
        if before.turn.number != s.turn.number {
            let next = s.turn.player;
            let passed = [next.other(), next].into_iter().skip(usize::from(s.turn.number - before.turn.number < 2));
            passed.clone().for_each(|q| self.repeats[at].turn_started(q));
            if passed.clone().any(|q| q == p) {
                self.held_by[at].clear();
            }
            if let Some(c) = self.to_strand[at].pop() {
                return Some(format!("{p:?}'s Haven lost its effect and its {} does not lie with none", c.name()));
            }
        }
        let undrawn = s.size(Loc::Deck(p)) + s.size(Loc::Discard(p));
        let short = puts < modes(0) && super::turn_goes_on(before, s) && undrawn > 0;
        if puts > modes(0) || puts != public(Verb::TopToVillage) || short {
            return Some(format!("{p:?} put {puts} cards on the Native Village mat for {} choices", modes(0)));
        }
        for (name, held, zone) in [
            ("Island mat", &self.island[at], Loc::IslandMat(p)),
            ("Native Village mat", &self.village[at], Loc::VillageMat(p)),
            ("Havens", &self.haven[at], Loc::Waiting(Group::haven(p))),
        ] {
            let lost = |k| self.lost[at].get(&s.id(k)).copied().unwrap_or(0);
            let stranded = |k| if name == "Havens" { i32::from(s.count(Loc::Stranded(p), k)) - lost(k) } else { 0 };
            let there: Cards = (s.kinds.slots())
                .map(|k| (s.id(k), i32::from(s.count(zone, k)) + stranded(k)))
                .filter(|&(_, n)| n != 0)
                .collect();
            if there != *held {
                return Some(format!("{p:?}'s {name} hold {there:?}, {held:?} by the choices and the log"));
            }
        }
        let waits = |e: &&crate::state::Listener| {
            e.player == p && e.policy.life == Life::NextStart && matches!(e.frame, Some(f) if f.card_id() == id::HAVEN)
        };
        let to_come: i32 = s.pending.entries().iter().filter(waits).map(|e| i32::from(e.count)).sum();
        let asked = s.decision().is_some_and(|d| (d.kind.asker, d.kind.step, d.subject) == (HOLD, RETURN, p));
        let held: i32 = self.haven[at].values().sum();
        let stranded = held - to_come - i32::from(asked);
        let lying = i32::from(s.size(Loc::Stranded(p))) - self.lost[at].values().sum::<i32>();
        self.counts.stranded += (lying - self.lying[at]) as u64;
        self.lying[at] = lying;
        (stranded != lying || stranded > self.may_strand[at]).then(|| {
            format!("{p:?}'s Havens hold {held} cards, {to_come} effects return one, and {lying} lie with none")
        })
    }

    /// Treasure Map in the public log: Golds come after a map that trashed itself and then a copy
    /// from hand, four or as many as the pile has, and after nothing less. An act with a cause of
    /// its own in `causes`, in a window of the run's trashes and gains or of another card, is no part
    /// of the run. `resolved`: the step ended with no card's effect waiting for an answer, so no
    /// play goes on. Each card a map trashed is added to `trashes`, which counts choices and sees
    /// none here.
    fn maps(
        &mut self,
        before: &State,
        log: &[Entry],
        causes: &[Option<CardId>],
        resolved: bool,
        trashes: &mut TrashRecord,
    ) -> Option<String> {
        let map = Some(id::TREASURE_MAP);
        let mut pile = before.slot_of(id::GOLD).map_or(0, |k| before.count(Loc::Supply, k));
        let mut run = self.run;
        for (e, cause) in log.iter().map(Some).zip(causes).chain(resolved.then_some((None, &None))) {
            let (verb, card) = match e {
                Some(Entry::Moved { verb: Verb::Shuffle | Verb::Reveal, .. }) => continue,
                Some(Entry::Moved { verb, cards, .. }) => (Some(*verb), cards.first().copied()),
                Some(Entry::Played { .. }) | None => (None, None),
                Some(_) => continue,
            };
            let gold = verb == Some(Verb::Gain) && card == Some(id::GOLD);
            if cause.is_some() {
                pile -= u8::from(gold);
                continue;
            }
            run = match run {
                Run::This | Run::Copy if gold => return Some(format!("Golds after one Treasure Map: {log:?}")),
                Run::Both { golds } if gold => Run::Both { golds: golds + 1 },
                Run::Both { golds } if golds > 4 || golds < 4 && pile > 0 => {
                    return Some(format!("{golds} Golds for two Treasure Maps, {pile} left: {log:?}"));
                }
                Run::Both { golds } => {
                    self.counts.pairs += 1;
                    self.counts.golds += u64::from(golds);
                    Run::Out
                }
                Run::This if (verb, card) == (Some(Verb::Trash), map) => Run::Both { golds: 0 },
                Run::This => {
                    self.counts.alone += 1;
                    Run::Out
                }
                Run::Copy | Run::Out => Run::Out,
            };
            pile -= u8::from(gold);
            let own = match (verb, card == map) {
                (Some(Verb::TrashThis), true) => {
                    run = Run::This;
                    true
                }
                (Some(Verb::Trash), true) => {
                    if run == Run::Out {
                        run = Run::Copy;
                    }
                    true
                }
                _ => false,
            };
            if let (true, Some(p)) = (own, e.and_then(player_of)) {
                trashes.by[p.index()] += 1;
                trashes.possessed += u64::from(before.turn.kind == TurnKind::Possessed && before.turn.player == p);
            }
        }
        self.run = run;
        None
    }
}

fn player_of(e: &Entry) -> Option<Player> {
    match e {
        Entry::Moved { player, .. } => Some(*player),
        _ => None,
    }
}

/// The card that moved itself out of play by its own instructions, to a mat or the trash.
fn left_play(e: &Entry) -> Option<CardId> {
    match e {
        Entry::Moved { verb: Verb::LeavePlay, cards, .. } => cards.first().copied(),
        // Procession trashes an Island that a Way kept in play: it goes to no mat.
        Entry::Moved { verb: Verb::TrashThis, cards, .. } => cards.first().copied().filter(|&c| c != id::ISLAND),
        _ => None,
    }
}
