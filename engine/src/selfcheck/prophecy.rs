//! The self-check's record of the Sun and the Prophecies (`docs/rules/cards/rising_sun.md`), read
//! from the choices and the public log, never from the engine's windows, steps or listener bits. Of
//! the state it reads what both players see: the Suns left, the Supply, the Actions left.
//!
//! - A play of an Omen takes one Sun, of the Reckless pile two, one that used a Way or that Enchantress
//!   replaced none; past the
//!   last one nothing. The Suns left are compared at each decision of a phase, and between two of
//!   them no more are gone than the plays took.
//! - While a Sun is left the Prophecy is neither offered nor answered.
//! - Growth: from the last Sun on, each Treasure gained lets the player who gained it gain one card
//!   that costs less, once, while the Supply has one.
//! - Great Leader: each play of an Action by the turn's player brings one Action after it, the play
//!   that took the last Sun and those around it too, those over before it not.
//! - Kind Emperor: one Action gained to the hand by the player who takes the last Sun, before that
//!   Omen draws, and one in each turn that starts later; none twice in a turn.

use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, info, CardId, Player, Slot, Types};
use crate::state::State;
use crate::turn::{Phase, TurnKind};
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

use super::reckless_pile;

/// Games with a Prophecy, and what was seen in them. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Prophecies {
    pub games: u64,
    /// Suns taken, plays of an Omen after the last one, and games in which the Prophecy came true.
    pub suns: u64,
    pub late: u64,
    pub came: u64,
    /// Cards Growth brought, Actions of Great Leader, cards Kind Emperor brought.
    pub grown: u64,
    pub led: u64,
    pub sent: u64,
}

impl Prophecies {
    pub(super) fn absorb(&mut self, later: &Prophecies) {
        let Prophecies { games, suns, late, came, grown, led, sent } = *later;
        self.games += games;
        self.suns += suns;
        self.late += late;
        self.came += came;
        self.grown += grown;
        self.led += led;
        self.sent += sent;
    }
}

/// An answer of the step and the turn it was given in.
#[derive(Clone, Copy, Debug)]
struct Answer {
    d: Decision,
    c: Choice,
    turn: u16,
}

/// How many times something is to happen: all of them, and those that surely are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Due {
    least: u64,
    most: u64,
}

impl Due {
    fn holds(self, n: u64) -> bool {
        (self.least..=self.most).contains(&n)
    }
}

#[derive(Clone, Debug)]
pub(super) struct ProphecyRecord {
    pub(super) counts: Prophecies,
    prophecy: CardId,
    /// The Suns left by the plays of the log: below 0 once an Omen was played past the last.
    left: i64,
    /// What the latest play took, which a Way used instead gives back.
    latest: i64,
    /// The last Sun went the second time a Reckless Omen was followed.
    second: bool,
    /// Of the step in hand.
    answers: Vec<Answer>,
    /// The basic Treasure bought at the latest decision of a phase, when that was its answer.
    bought: Option<CardId>,
    /// The Treasures each player gained that Growth has not answered, and whether it must.
    owing: [Vec<(CardId, bool)>; Player::COUNT],
    /// Since the last decision of a phase: the plays of Actions, and the Actions Great Leader gave.
    plays: Due,
    led: u64,
    /// The turns in which Kind Emperor is due and not compared yet, and the turns of its answers.
    turns: Vec<(u16, Due)>,
    sent: Vec<u16>,
}

fn gain_of(e: &Entry) -> Option<(Player, CardId)> {
    match e {
        Entry::Moved { player, verb: Verb::Gain, cards, .. } => cards.first().map(|&c| (*player, c)),
        _ => None,
    }
}

fn phase_decision(s: &State) -> bool {
    s.decision().is_none_or(|d| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 0)))
}

/// Whether the Supply surely has, and may have, a card that fits: a card of a pile of several kinds
/// can lie under another. The piles beside the Supply (Will-o'-Wisp) do not count.
fn supply_has(s: &State, fits: impl Fn(Slot) -> bool) -> (bool, bool) {
    let there: Vec<Slot> =
        s.kinds.slots().filter(|&k| s.in_supply(k) && s.count(Loc::Supply, k) > 0 && fits(k)).collect();
    let alone = |k: Slot| s.kinds.slots().filter(|&o| s.pile_of(o) == s.pile_of(k)).count() == 1;
    (there.iter().any(|&k| alone(k)), !there.is_empty())
}

/// `supply_has` over a step: surely when both ends have one, perhaps when either has.
fn step_has(before: &State, s: &State, fits: impl Fn(&State, Slot) -> bool) -> (bool, bool) {
    let [a, b] = [before, s].map(|s| supply_has(s, |k| fits(s, k)));
    (a.0 && b.0, a.1 || b.1)
}

fn costs_less(s: &State, c: CardId, than: CardId) -> bool {
    match (s.slot_of(c), s.slot_of(than)) {
        (Some(c), Some(than)) => s.cost_of(c).lt(s.cost_of(than)),
        _ => false,
    }
}

impl ProphecyRecord {
    pub(super) fn of(s: &State) -> Option<ProphecyRecord> {
        let prophecy = s.landscapes.ids.as_slice().iter().find(|&&c| info(c).types.has(Types::PROPHECY));
        prophecy.map(|&prophecy| ProphecyRecord {
            counts: Prophecies { games: 1, ..Prophecies::default() },
            prophecy,
            left: i64::from(s.observe(Player::P0).sun()),
            latest: 0,
            second: false,
            answers: Vec::new(),
            owing: Default::default(),
            bought: None,
            plays: Due::default(),
            led: 0,
            turns: Vec::new(),
            sent: Vec::new(),
        })
    }

    /// One answer, the agent's or the run loop's, given in turn `turn`.
    pub(super) fn see(&mut self, d: Decision, c: Choice, turn: u16) {
        self.answers.push(Answer { d, c, turn });
    }

    /// The first difference after the step in which `c` answered `d` and led from `before` to `s`,
    /// with P0's `log` of it, of which `own` entries came before the turn that began in it. The Actions
    /// of Great Leader and Conclave that came in the step are counted as there in `before`. `other` is the
    /// play in `log` whose instructions another effect replaced (`super::replaced`).
    pub(super) fn differs(
        &mut self,
        (before, s): (&State, &State),
        d: Decision,
        c: Choice,
        log: &[Entry],
        (own, other): (usize, Option<usize>),
    ) -> Option<String> {
        let answers = std::mem::take(&mut self.answers);
        if phase_decision(before) {
            let basic = |c: &CardId| [id::COPPER, id::SILVER, id::GOLD, id::PLATINUM].contains(c);
            self.bought = match (d.kind.asker, c) {
                (Asker::Turn(Phase::Buy), Choice::Card(card)) => Some(card).filter(basic),
                _ => None,
            };
        }
        let sun = [before, s].map(|s| i64::from(s.observe(Player::P1).sun()));
        let last = self.takes(before, s, (d, c), log, other);
        let wrong = self.suns_differ(s, sun);
        // Where in the log the last Sun went: before all of it, when it was gone or a Way was asked.
        let from = last.map_or(0, |i| i + 1);
        self.count_plays(before, s, (d, c), log, sun[1] == 0, from);
        let offered = |s: &State| s.decision().is_some() && s.legal().contains(Choice::Card(self.prophecy));
        let acts = |a: &Answer| a.d.kind.asker == Asker::Card(self.prophecy) || a.c == Choice::Card(self.prophecy);
        if sun[1] > 0 {
            let early = offered(s) || answers.iter().any(acts);
            let early = early.then(|| format!("{} acts with {} Suns left", self.prophecy.name(), sun[1]));
            if phase_decision(s) {
                self.plays = Due::default();
            }
            return wrong.or(early);
        }
        let came = sun[0] > 0;
        self.counts.came += u64::from(came);
        wrong.or_else(|| match self.prophecy {
            id::GROWTH => self.growth(before, s, &answers, &log[from..]),
            id::GREAT_LEADER => self.leader(before, s, &answers, log, came),
            id::KIND_EMPEROR => {
                let turn = if from > 0 && from > own { s.turn.number } else { before.turn.number };
                self.emperor(before, s, &answers, log, came.then_some((from, turn)))
            }
            _ => None,
        })
    }

    /// Counts the Suns the plays of the step take, and tells which entry took the last.
    fn takes(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        log: &[Entry],
        other: Option<usize>,
    ) -> Option<usize> {
        if let (Asker::Turn(_), 2, Choice::Card(_)) = (d.kind.asker, d.kind.step, c) {
            self.left += std::mem::take(&mut self.latest);
        }
        let mut last = None;
        let mut called = called(d, c);
        for (i, e) in log.iter().enumerate() {
            let &Entry::Played { player, card, how } = e else { continue };
            if called == Some(card) {
                called = None;
                continue;
            }
            // The Mouse's card is played in place of the card that used the Way.
            if how == Play::Aside {
                self.left += self.latest;
            }
            self.latest = 0;
            let heir = match s.inherited(player) {
                crate::state::Heir::Bought(Some(k)) if card == id::ESTATE => s.id(k),
                _ => card,
            };
            if !info(heir).types.has(Types::OMEN) || other == Some(i) {
                continue;
            }
            self.counts.late += u64::from(self.left <= 0);
            let follows = 1 + i64::from(reckless_pile(before) == Some(card));
            if self.left > 0 && self.left <= follows {
                last = Some(i);
                self.second = follows == 2 && self.left == 2;
            }
            self.left -= follows;
            self.latest = follows;
        }
        last
    }

    fn suns_differ(&mut self, s: &State, sun: [i64; 2]) -> Option<String> {
        let due = self.left.max(0);
        self.counts.suns += (sun[0] - sun[1]).max(0) as u64;
        let right = sun[1] == due || sun[1] > due && !phase_decision(s);
        (!right || sun[1] > sun[0]).then(|| format!("{} Suns left after {}, {due} due", sun[1], sun[0]))
    }

    /// `log`: the step's, from the last Sun on.
    fn growth(&mut self, before: &State, s: &State, answers: &[Answer], log: &[Entry]) -> Option<String> {
        let given = |a: &Answer| match (a.d.kind.asker, a.c) {
            (Asker::Card(id::GROWTH), Choice::Card(card)) => Some((a.d.subject, card)),
            _ => None,
        };
        let mut given = answers.iter().filter_map(given).peekable();
        let mut grown = Vec::new();
        // An answer is for a card gained before the one it brings; another card can gain that kind too.
        for (p, card) in log.iter().filter_map(gain_of) {
            if given.peek() == Some(&(p, card)) && self.waits(before, s, p, card).is_some() {
                given.next();
                self.grow(before, s, p, card);
                grown.push(card);
            }
            if before.slot_of(card).is_some_and(|k| before.types_of(k).has(Types::TREASURE)) {
                let (surely, perhaps) = step_has(before, s, |s, k| costs_less(s, s.id(k), card));
                if perhaps {
                    self.owing[p.index()].push((card, surely));
                }
            }
        }
        // What another effect of the same window gained first can be the last cheaper card.
        for (t, surely) in self.owing.iter_mut().flatten() {
            *surely &= supply_has(s, |k| costs_less(s, s.id(k), *t)).0;
        }
        for (p, card) in given {
            if let Some(wrong) = self.grow(before, s, p, card) {
                return Some(wrong);
            }
            grown.push(card);
        }
        if let Some(wrong) = not_gained(&grown, log) {
            return Some(wrong);
        }
        // Bought with nothing else in progress: a basic Treasure gains nothing by itself, so all that
        // comes is Growth's, but the second one of two cards.
        if let (Some(_), [_], [card]) = (self.bought, answers, &grown[..]) {
            let copies = log.iter().filter_map(gain_of).filter(|(_, c)| c == card).count();
            if copies > 1 && ![id::PORT, id::EXPERIMENT].contains(card) {
                return Some(format!("Growth gained {copies} cards {}: {log:?}", card.name()));
            }
        }
        if !phase_decision(s) {
            return None;
        }
        let owing = std::mem::take(&mut self.owing);
        let left = owing.iter().flatten().find(|(_, surely)| *surely);
        left.map(|(t, _)| format!("Growth brought no card for a {}", t.name()))
    }

    /// The latest Treasure of `p` still waiting that costs more than `card`.
    fn waits(&self, before: &State, s: &State, p: Player, card: CardId) -> Option<usize> {
        let cheaper = |&(t, _): &(CardId, bool)| costs_less(before, card, t) || costs_less(s, card, t);
        self.owing[p.index()].iter().rposition(cheaper)
    }

    /// Growth gave `p` this card.
    fn grow(&mut self, before: &State, s: &State, p: Player, card: CardId) -> Option<String> {
        self.counts.grown += 1;
        let i = self.waits(before, s, p, card);
        let owing = &mut self.owing[p.index()];
        match i {
            Some(i) => {
                owing.remove(i);
                None
            }
            None => Some(format!("Growth gave {p:?} a {} for none of {owing:?}", card.name())),
        }
    }

    /// Counts the plays of Actions in `log`: due an Action each when the Prophecy is `true_now` and the
    /// play came at `from` or later.
    fn count_plays(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        log: &[Entry],
        true_now: bool,
        from: usize,
    ) {
        let mut called = called(d, c);
        for (i, e) in log.iter().enumerate() {
            let &Entry::Played { player, card, .. } = e else { continue };
            if called == Some(card) {
                called = None;
                continue;
            }
            let action = before.slot_of(card).is_some_and(|k| before.types_of(k).has(Types::ACTION));
            let turn = player == before.turn.player || player == s.turn.player;
            let one = u64::from(action && turn);
            self.plays.most += one;
            self.plays.least += if true_now && i >= from { one } else { 0 };
        }
    }

    /// `came`: the last Sun went in the step.
    fn leader(&mut self, before: &State, s: &State, answers: &[Answer], log: &[Entry], came: bool) -> Option<String> {
        // Of the plays before the last Sun, the Omen's own is not over (Q-0225).
        self.plays.least += u64::from(came);
        let picks = |a: &&Answer| matches!((a.d.kind.asker, a.d.kind.step), (Asker::Turn(_), 1));
        let led = answers.iter().filter(picks).filter(|a| a.c == Choice::Card(id::GREAT_LEADER)).count() as u64;
        self.led += led;
        self.counts.led += led;
        let same = s.turn.number == before.turn.number;
        if led == 1 && answers.len() == 1 && log.is_empty() && same && s.turn.phase == before.turn.phase {
            let (had, has) = (before.turn.actions, s.turn.actions);
            if has != had {
                return Some(format!("Great Leader left {has} Actions, {had} due"));
            }
        }
        let (plays, led) = (self.plays, self.led);
        if led > plays.most {
            return Some(format!("Great Leader gave {led} Actions for {} plays", plays.most));
        }
        if !phase_decision(s) {
            return None;
        }
        (self.plays, self.led) = Default::default();
        (!plays.holds(led)).then(|| format!("Great Leader gave {led} Actions, {plays:?} due"))
    }

    /// `came`: the last Sun went in the step, before this entry of `log`, in this turn.
    fn emperor(
        &mut self,
        before: &State,
        s: &State,
        answers: &[Answer],
        log: &[Entry],
        came: Option<(usize, u16)>,
    ) -> Option<String> {
        let (now, was) = (s.turn.number, before.turn.number);
        let (surely, perhaps) = step_has(before, s, |s, k| s.types_of(k).has(Types::ACTION));
        let due = Due { least: u64::from(surely), most: u64::from(perhaps) };
        if let Some((_, turn)) = came {
            self.turns.push((turn, due));
        }
        let started = |n: &u16| came.is_none_or(|(_, turn)| *n > turn);
        self.turns.extend((was + 1..=now).filter(started).map(|n| (n, due)));
        let mut gained = Vec::new();
        for a in answers {
            let (Asker::Card(id::KIND_EMPEROR), Choice::Card(card)) = (a.d.kind.asker, a.c) else { continue };
            self.counts.sent += 1;
            gained.push(card);
            let action = |s: &State| s.slot_of(card).is_some_and(|k| s.types_of(k).has(Types::ACTION));
            if !action(before) && !action(s) {
                return Some(format!("Kind Emperor gave a {}", card.name()));
            }
            if !self.turns.iter().any(|&(n, _)| n == a.turn) {
                return Some(format!("Kind Emperor gave a {} once more in turn {}", card.name(), a.turn));
            }
            self.sent.push(a.turn);
        }
        if let Some(wrong) = not_gained(&gained, log) {
            return Some(wrong);
        }
        // An Omen is the turn player's, and so is the start of a turn. A possessor gains in their place.
        for a in answers.iter().filter(|a| a.d.kind.asker == Asker::Card(id::KIND_EMPEROR)) {
            let (Choice::Card(card), Some(at)) = (a.c, [before, s].into_iter().find(|s| s.turn.number == a.turn))
            else {
                continue;
            };
            let p = at.turn.player;
            let to = if at.turn.kind == TurnKind::Possessed { p.other() } else { p };
            if a.d.subject != p || !log.iter().any(|e| gain_of(e) == Some((to, card))) {
                return Some(format!("Kind Emperor's {} of turn {} is not {to:?}'s: {log:?}", card.name(), a.turn));
            }
        }
        if let ([a], [card], [e]) = (answers, &gained[..], log) {
            let hand = |s: &State, p| s.slot_of(*card).map_or(0, |k| s.count(Loc::Hand(p), k));
            let p = a.d.subject;
            let mine = gain_of(e) == Some((p, *card)) && before.turn.kind != TurnKind::Possessed;
            if mine && now == was && hand(s, p) != hand(before, p) + 1 {
                return Some(format!("Kind Emperor's {} is not in the hand", card.name()));
            }
        }
        // The question comes in the middle of the Omen's instructions, before its card is drawn.
        let asks = s.decision().filter(|d| d.kind.asker == Asker::Card(id::KIND_EMPEROR));
        if let Some((from, turn)) = came {
            if surely && asks.is_none() && !self.sent.contains(&turn) {
                return Some("Kind Emperor asked nothing at the last Sun".to_string());
            }
            let drew = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::Draw, .. });
            // The second time of a Reckless Omen comes after the cards of the first.
            if asks.is_some() && !self.second && turn == now && log[from..].iter().any(drew) {
                return Some(format!("Kind Emperor came after the Omen's card: {log:?}"));
            }
        }
        // A turn is over, or its start is.
        let over = |n: u16| n < now || s.result.is_some() || phase_decision(s) && s.turn.phase != Phase::Start;
        let sent = &mut self.sent;
        let mut wrong = None;
        self.turns.retain(|&(n, due)| {
            let done = over(n);
            let times = sent.iter().filter(|&&t| t == n).count() as u64;
            if done && !due.holds(times) {
                wrong = Some(format!("Kind Emperor gave {times} cards in turn {n}, {due:?} due"));
            }
            sent.retain(|&t| !done || t != n);
            !done
        });
        wrong
    }
}

/// The card `c` calls from the Tavern mat, which the log shows as played.
fn called(d: Decision, c: Choice) -> Option<CardId> {
    match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(_), 1, Choice::Card(card)) => Some(card),
        _ => None,
    }
}

/// A card chosen that the log does not show gained.
fn not_gained(chosen: &[CardId], log: &[Entry]) -> Option<String> {
    let times = |c: CardId| chosen.iter().filter(|&&x| x == c).count();
    let gained = |c: CardId| log.iter().filter_map(gain_of).filter(|&(_, x)| x == c).count();
    let short = chosen.iter().find(|&&c| gained(c) < times(c));
    short.map(|c| format!("the Prophecy's {} was not gained: {log:?}", c.name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Steps;
    use crate::selfcheck::kit::{card, Game, P0, P1};
    use crate::selfcheck::Watched;
    use crate::setup::Kingdom;
    use crate::state::Rules;
    use crate::view::Journal;

    type Spoil = fn(&mut Game, &mut Vec<Entry>, &mut Vec<Answer>);

    /// What the record says of the choices `picks` from `g`, when `spoil` changes what the last of
    /// them leaves: the state, the log or the answers the record is shown.
    fn says(mut g: Game, picks: &[Choice], spoil: Spoil) -> String {
        let mut r = ProphecyRecord::of(&g.s).expect("a game with a Prophecy");
        for (i, &c) in picks.iter().enumerate() {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            r.see(d, c, before.turn.number);
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            let mut steps = Steps::measuring();
            g.s.step_with(c, &mut watched, &mut steps).expect("legal");
            g.rng = watched.inner;
            steps.take_auto().iter().for_each(|a| r.see(a.decision, a.choice, a.number));
            let mut log = watched.journal.in_order_seen_by(P0);
            let began = g.s.turn.number != before.turn.number;
            let next = if began { watched.journal.latest_turn_seen_by(P0).len() } else { 0 };
            let own = log.len() - next;
            if i + 1 == picks.len() {
                spoil(&mut g, &mut log, &mut r.answers);
            }
            let mut raised = before;
            raised.turn.actions += r.answers.iter().filter(|a| led(a)).count() as u8;
            if let Some(wrong) = r.differs((&raised, &g.s), d, c, &log, (own.min(log.len()), None)) {
                return wrong;
            }
        }
        String::new()
    }

    /// `picks` are right by the record, and wrong with each of `spoils`, for the reason it names.
    fn finds(name: &str, g: Game, picks: &[Choice], spoils: &[(&str, Spoil)]) {
        assert_eq!(says(g, picks, |_, _, _| {}), "", "{name}");
        for (i, &(why, spoil)) in spoils.iter().enumerate() {
            let said = says(g, picks, spoil);
            assert!(said.contains(why), "{name}, wrong {i}: {said:?} without {why:?}");
        }
    }

    /// P0's Action phase with `hand`, and `suns` left.
    fn game(prophecy: &str, piles: &[&str], more: &[&str], suns: u8, hand: &[CardId]) -> Game {
        let k = Kingdom::from_names(&[&["Poet"], piles].concat(), &[&[prophecy], more].concat());
        let mut g = Game::of(k.expect("cards the loop runs"), Rules::default(), 43);
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.set_sun(suns);
        g
    }

    fn led(a: &Answer) -> bool {
        a.c == Choice::Card(id::GREAT_LEADER)
    }

    fn doubled(log: &mut Vec<Entry>, card: CardId) {
        let i = log.iter().position(|e| gain_of(e).is_some_and(|(_, c)| c == card)).expect("gained");
        log.insert(i, log[i].clone());
    }

    #[test]
    fn the_record_counts_the_suns() {
        let one = &[("5 Suns left after 5, 4 due", (|g, _, _| g.s.landscapes.sun = 5) as Spoil)];
        finds("one Poet", game("Great Leader", &["Village"], &[], 5, &[id::POET, id::POET]), &[card(id::POET)], one);
        let more = &[("3 Suns left after 5, 4 due", (|g, _, _| g.s.landscapes.sun = 3) as Spoil)];
        finds("one Poet", game("Great Leader", &["Village"], &[], 5, &[id::POET, id::POET]), &[card(id::POET)], more);
        let none: &[(&str, Spoil)] = &[("4 Suns left after 5, 5 due", |g, _, _| g.s.landscapes.sun = 4)];
        let ox = game("Great Leader", &["Village"], &["Way of the Ox"], 5, &[id::POET, id::POET]);
        finds("a Way", ox, &[card(id::POET), card(id::WAY_OF_THE_OX)], none);
        let twice: &[(&str, Spoil)] = &[("4 Suns left after 5, 3 due", |g, _, _| g.s.landscapes.sun = 4)];
        let throne = game("Great Leader", &["Throne Room"], &[], 5, &[id::THRONE_ROOM, id::POET, id::POET]);
        finds("a Throne Room", throne, &[card(id::THRONE_ROOM), card(id::POET)], twice);
        let k = Kingdom::from_names(&["Poet"], &["Great Leader", "Reckless"])
            .and_then(|k| k.with_trait("Reckless", "Poet"));
        let mut g = Game::of(k.expect("runs"), Rules::default(), 43);
        g.arrange(P0, &[id::POET, id::POET], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        finds("a Reckless Poet", g, &[card(id::POET)], twice);
    }

    /// Each Prophecy before its time, not at all, and once too often.
    #[test]
    fn the_record_reports_a_prophecy_that_acts_early_not_at_all_or_twice() {
        let hand = [id::POET, id::VILLAGE, id::VILLAGE];
        let poet = &[card(id::POET)];
        let early: Spoil = |g, _, a| {
            let d = g.s.decision().expect("a decision");
            a.push(Answer { d, c: Choice::Card(id::GREAT_LEADER), turn: 1 });
        };
        let g = game("Great Leader", &["Village"], &[], 2, &hand);
        finds("Great Leader", g, poet, &[("acts with 1 Suns left", early)]);
        let missed: Spoil = |_, _, a| a.retain(|a| !led(a));
        let twice: Spoil = |_, _, a| {
            let again = *a.iter().find(|a| led(a)).expect("it acted");
            a.push(again);
        };
        let g = game("Great Leader", &["Village"], &[], 1, &hand);
        finds("the last Sun", g, poet, &[("gave 0 Actions", missed), ("gave 2 Actions", twice)]);
        let two = [card(id::POET), card(id::VILLAGE)];
        finds("Great Leader", g, &two, &[("gave 0 Actions", missed), ("gave 2 Actions", twice)]);
        let mut g = game("Great Leader", &["Village"], &[], 1, &hand);
        g.ask_everything();
        let picks = [card(id::POET), card(id::GREAT_LEADER)];
        let picks_two = [&picks[..], &[card(id::VILLAGE), card(id::GREAT_LEADER)]].concat();
        let actions: &[(&str, Spoil)] = &[
            ("Great Leader left", |g, _, _| g.set_actions(g.actions() - 1)),
            ("Great Leader left", |g, _, _| g.set_actions(g.actions() + 1)),
        ];
        finds("its Action", g, &picks, actions);
        finds("its Action", g, &picks_two, actions);

        let mut g = game("Growth", &["Village"], &[], 1, &[id::POET, id::COPPER]);
        g.until(P0, Phase::Buy);
        g.run_steps(&[crate::turn::Step::TakeSun { player: P0 }]);
        g.add_coins(8);
        g.set_buys(2);
        let bought = &[card(id::GOLD)];
        finds("a Gold", g, bought, &[("Growth brought no card for a Gold", |g, _, _| g.step(card(id::DUCHY)))]);
        let picks = [card(id::GOLD), card(id::DUCHY)];
        finds(
            "Growth",
            g,
            &picks,
            &[
                ("was not gained", |_, log, _| log.clear()),
                ("gained 2 cards", |_, log, _| doubled(log, id::DUCHY)),
                ("for none of", |_, log, a| {
                    doubled(log, id::DUCHY);
                    a.push(a[0]);
                }),
            ],
        );

        let mut g = game("Kind Emperor", &["Village"], &[], 1, &[id::POET]);
        let drew = |g: &mut Game, log: &mut Vec<Entry>, _: &mut Vec<Answer>| {
            let gold = vec![id::GOLD];
            _ = g;
            log.push(Entry::Moved { player: P0, verb: Verb::Draw, count: 1, cards: gold, top: None });
        };
        let skipped: Spoil = |g, _, _| g.step(card(id::VILLAGE));
        finds("the last Sun", g, poet, &[("after the Omen's card", drew), ("asked nothing", skipped)]);
        let picks = [card(id::POET), card(id::VILLAGE)];
        finds(
            "Kind Emperor",
            g,
            &picks,
            &[
                ("was not gained", |_, log, _| log.retain(|e| gain_of(e).is_none())),
                ("gave 2 cards in turn 1", |_, log, a| {
                    doubled(log, id::VILLAGE);
                    a.push(a[0]);
                }),
            ],
        );
        g.step(card(id::POET));
        g.step(card(id::VILLAGE));
        while g.turn().0 == P0
            && g.legal() != [Choice::Stop]
            && !matches!(g.asks(), Some((_, Asker::Turn(Phase::Buy), 0)))
        {
            g.step(Choice::Stop);
        }
        let turn = [Choice::Stop];
        finds("the next turn", g, &turn, &[("gave 0 cards in turn 2", skipped)]);
        let picks = [Choice::Stop, card(id::VILLAGE)];
        finds(
            "the next turn",
            g,
            &picks,
            &[("gave 2 cards in turn 2", |_, log, a| {
                doubled(log, id::VILLAGE);
                a.push(a[0]);
            })],
        );
    }
    /// Haggler, chosen before Growth in the window of one Silver, takes the last cheaper card: Growth has
    /// none to bring. With more Coppers in the pile it is due, and the record misses its card.
    #[test]
    fn a_listener_that_takes_the_last_cheaper_card_leaves_growth_nothing() {
        // Growth's Copper and its answer, when there is one, are kept from the record.
        let kept_back: Spoil = |_, log, answers| {
            let had = answers.len();
            answers.retain(|a| a.d.kind.asker != Asker::Card(id::GROWTH));
            if answers.len() < had {
                let last = log.iter().rposition(|e| gain_of(e) == Some((P0, id::COPPER)));
                log.remove(last.expect("Growth's Copper"));
            }
        };
        for (left, why) in [(1, ""), (4, "Growth brought no card for a Silver")] {
            let mut g = game("Growth", &["Haggler"], &[], 1, &[id::HAGGLER]);
            g.run_steps(&[crate::turn::Step::TakeSun { player: P0 }]);
            g.play(id::HAGGLER);
            g.until(P0, Phase::Buy);
            g.add_coins(3);
            for (c, keep) in [(id::CURSE, 0), (id::ESTATE, 0), (id::COPPER, left)] {
                g.drain(c, g.count(Loc::Supply, c) - keep);
            }
            assert_eq!(says(g, &[id::SILVER, id::HAGGLER].map(card), kept_back), why, "{left} Coppers");
        }
    }

    /// The card of the last Sun is the taker's: the record names a gain that the other player made.
    #[test]
    fn the_record_reports_the_last_sun_s_card_given_to_the_other_player() {
        let g = game("Kind Emperor", &["Village"], &[], 1, &[id::POET]);
        let other: Spoil = |_, log, a| {
            a[0].d.subject = P1;
            for e in log {
                if let Entry::Moved { player, verb: Verb::Gain, .. } = e {
                    *player = P1;
                }
            }
        };
        finds("the last Sun", g, &[card(id::POET), card(id::VILLAGE)], &[("Kind Emperor", other)]);
    }
}
