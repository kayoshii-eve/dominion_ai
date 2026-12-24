//! The self-check's record of the cards that lie apart: the Island and Native Village mats, the
//! cards Haven holds, and the pairs Treasure Map trashes. Kept from the choices and from the
//! public log, never read from the zones, which it is compared with after every step.

use std::collections::BTreeMap;

use super::TrashRecord;
use crate::card::Me;
use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, CardId, Player, Slot};
use crate::state::{Life, State};
use crate::turn::TurnKind;
use crate::view::{Entry, Verb};
use crate::zones::{Group, Loc};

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

/// The decisions whose answer trashes a card of any kind from a hand by itself (`Verb::Trash`), as
/// Treasure Map's copy is trashed: the card and its pause's position in the card's frame list.
const TRASH_ONE: [(CardId, u8); 54] = [
    (id::DAME_ANNA, 1),
    (id::DAME_JOSEPHINE, 1),
    (id::DAME_MOLLY, 1),
    (id::DAME_NATALIE, 1),
    (id::DAME_SYLVIA, 1),
    (id::SIR_BAILEY, 1),
    (id::SIR_DESTRY, 1),
    (id::SIR_MARTIN, 1),
    (id::SIR_MICHAEL, 1),
    (id::SIR_VANDER, 1),
    (id::DAME_ANNA, 2),
    (id::FARMLAND, 0),
    (id::SMALL_CASTLE, 1),
    (id::GOAT, 0),
    (id::DUCAT, 0),
    (id::SEWERS, 0),
    (id::ENHANCE, 0),
    (id::REMODEL, 0),
    (id::SALVAGER, 0),
    (id::RATCATCHER, 0),
    (id::APPRENTICE, 0),
    (id::TRANSMUTE, 0),
    (id::THE_FLAMES_GIFT, 0),
    (id::SCRAP, 0),
    (id::MAROON, 0),
    (id::CRUCIBLE, 0),
    (id::ROPE, 1),
    (id::ENLARGE, 0),
    (id::ENLARGE, 3),
    (id::TRADE, 0),
    (id::AMULET, 2),
    (id::TRANSMOGRIFY, 0),
    (id::RATS, 1),
    (id::SPICE_MERCHANT, 0),
    (id::DEVELOP, 0),
    (id::JACK_OF_ALL_TRADES, 2),
    (id::UPGRADE, 0),
    (id::REPLACE, 0),
    (id::SACRIFICE, 0),
    (id::RITUAL, 1),
    (id::ADVANCE, 0),
    (id::ALTAR, 0),
    (id::FORAGER, 0),
    (id::JUNK_DEALER, 0),
    (id::EXPAND, 0),
    (id::BISHOP, 0),
    (id::BISHOP, 1),
    (id::REMAKE, 0),
    (id::MODIFY, 0),
    (id::CARPENTER, 0),
    (id::HIDEOUT, 0),
    (id::OLD_WITCH, 0),
    (id::RICE_BROKER, 0),
    (id::WAY_OF_THE_GOAT, 0),
];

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
    /// The move a Watchtower's answer at the start of the step makes.
    tower: Option<Verb>,
    pub(super) counts: Mats,
    /// The cards a Way sent from play back to their pile in the step: they left play under the
    /// same verb as an Island does for its mat.
    sent: Vec<(Player, CardId)>,
    island: [Cards; Player::COUNT],
    village: [Cards; Player::COUNT],
    /// Every card Havens set aside and did not return, whether an effect returns it or none.
    haven: [Cards; Player::COUNT],
    /// The most of them that may have none: a Throne Room or King's Court that is not in play
    /// itself picked a Haven, and the effects after the first play's are lost (Q-0020); two cards a
    /// play when Reckless.
    may_strand: [i32; Player::COUNT],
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
        let in_place = play.is_some_and(|me| me.in_play().is_none());
        let again = match d.kind.asker {
            Asker::Card(id::THRONE_ROOM) => 1,
            Asker::Card(id::KINGS_COURT) => 2,
            _ => 0,
        };
        if in_place && c == Choice::Card(id::HAVEN) {
            self.may_strand[d.subject.index()] += 2 * again;
        }
        if let (Asker::Card(id::WATCHTOWER), 0, Choice::Mode(to)) = (d.kind.asker, d.kind.step, c) {
            self.tower = Some(if to == 0 { Verb::Trash } else { Verb::TakeMoved });
        }
        let trashes_a_map = c == Choice::Card(id::TREASURE_MAP)
            && matches!(d.kind.asker, Asker::Card(by) if TRASH_ONE.contains(&(by, d.kind.step)));
        if [PUT, MAT, HOLD].contains(&d.kind.asker) || trashes_a_map {
            self.chosen.push((d.kind.asker, d.kind.step, d.subject, c));
        }
    }

    /// The first difference after the step from `before` to `s`. `logs`: what each player saw of
    /// the step's acts, in order.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        logs: &[Vec<Entry>; Player::COUNT],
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
        let maps = chosen.iter().filter(|(by, ..)| ![PUT, MAT, HOLD].contains(by)).count();
        let resolved = s.decision().is_none_or(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        self.maps(before, &logs[0], maps, resolved, trashes)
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
            match e {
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
                Entry::Moved { player, verb: Verb::Stranded, .. } if *player == p => {
                    for (c, n) in std::mem::take(&mut self.group[at]) {
                        add(&mut self.lost[at], c, n);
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
    /// from hand, four or as many as the pile has, and after nothing less. `chosen`: maps another
    /// card's choice trashed in this step. `resolved`: the step ended with no card's effect
    /// waiting for an answer, so no play goes on. Each card a map trashed is added to `trashes`,
    /// which counts choices and sees none here. A map that a War turned up is that Hex's
    /// (`HexRecord::trashes`): the first card its receiver trashes after it.
    fn maps(
        &mut self,
        before: &State,
        log: &[Entry],
        mut chosen: usize,
        resolved: bool,
        trashes: &mut TrashRecord,
    ) -> Option<String> {
        let map = Some(id::TREASURE_MAP);
        let mut pile = before.slot_of(id::GOLD).map_or(0, |k| before.count(Loc::Supply, k));
        let mut run = self.run;
        let mut square = false;
        let mut war = None;
        // Sewers acts in the windows between a map's two trashes and its Golds.
        let sewers = [Player::P0, Player::P1].iter().any(|&p| before.owns_project(p, id::SEWERS));
        // Watchtower's question and its move of a gained card are no part of the run, and its trash is
        // a choice.
        let mut sent = std::mem::take(&mut self.tower);
        for e in log.iter().map(Some).chain(resolved.then_some(None)) {
            let (verb, card) = match e {
                Some(Entry::Moved { verb, cards, .. }) => (Some(*verb), cards.first().copied()),
                _ => (None, None),
            };
            if (verb, card) == (Some(Verb::Reveal), Some(id::WATCHTOWER))
                || sent.take().is_some_and(|v| verb == Some(v))
            {
                continue;
            }
            // A Market Square discarded in reply to a trash, and its Gold, are no part of the run.
            if (verb, card) == (Some(Verb::Discard), Some(id::MARKET_SQUARE)) {
                square = true;
                continue;
            }
            let gold = verb == Some(Verb::Gain) && card == Some(id::GOLD);
            if std::mem::take(&mut square) && gold {
                pile -= 1;
                continue;
            }
            // What another card's choice trashes there is not the map's copy, a map included, and
            // neither is what that trash does.
            let window = sewers && e.is_some() && !gold && ((verb, card) != (Some(Verb::Trash), map) || chosen > 0);
            run = match run {
                Run::This | Run::Both { golds: 0 } if window => run,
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
                Run::Copy => Run::Out,
                Run::Out => Run::Out,
            };
            pile -= u8::from(gold);
            if let Some(Entry::Received { player, fate: id::WAR }) = e {
                war = Some(*player);
            }
            let wars = verb == Some(Verb::Trash) && war.is_some() && e.and_then(player_of) == war;
            war = war.filter(|_| !wars);
            let own = match (verb, card == map) {
                (Some(Verb::Trash), true) if wars => false,
                (Some(Verb::TrashThis), true) => {
                    run = Run::This;
                    true
                }
                (Some(Verb::Trash), true) if chosen > 0 => {
                    chosen -= 1;
                    false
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
        Entry::Moved { verb: Verb::LeavePlay | Verb::TrashThis, cards, .. } => cards.first().copied(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decision that trashes one card from a hand stands in both lists. Left out of
    /// `TRASH_ONE` are those of `TRASHING` that cannot trash a Treasure Map by itself from a
    /// hand: Bandit's, Lookout's and Sentinel's looked-at cards, the sets of Chapel, Steward, Trading Post and Sea Trade,
    /// Mine's Treasure, Moneylender's Copper, Pooka's Treasure, and Salt the Earth's card of the Supply.
    #[test]
    fn the_two_lists_of_trashing_decisions_agree() {
        let sets = [id::CHAPEL, id::STEWARD, id::TRADING_POST, id::SEA_TRADE, id::SOUK];
        let apart = [
            &sets[..],
            &[
                id::BANDIT,
                id::LOOKOUT,
                id::SENTINEL,
                id::MINE,
                id::MONEYLENDER,
                id::POOKA,
                id::SALT_THE_EARTH,
                id::FORGE,
            ],
        ]
        .concat();
        for t in super::super::TRASHING {
            assert_eq!(TRASH_ONE.contains(&t), !apart.contains(&t.0), "{} step {}", t.0.name(), t.1);
        }
    }
}
