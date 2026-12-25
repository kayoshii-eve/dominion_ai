//! The self-check's record of the effects that last until their player's next turn: the Curses of
//! Swamp Hag, the Attacks Lighthouse keeps off, the first Actions Enchantress replaces. Kept apart
//! from the engine's table: what lasts is read from the plays of the public log and the choices,
//! what it did from the gains, the answers and the players the engine's Attacks reached. Compared
//! at every decision of a phase, when all that a play or a purchase started is done.

use crate::decision::{Asker, Choice, Decision};
use crate::frame::Started;
use crate::ids::{id, CardId, Player, Types};
use crate::state::{State, Uses};
use crate::turn::{Phase, When};
use crate::view::{Entry, Play, Verb};
use crate::zones::{Loc, PlayRef};

use super::beside::Beside;
use super::repeats::{Repeats, Told};
use super::{is_landscape, reckless_pile, Asked};

/// Attacks whose every play that follows its instructions reaches the other player, unless a Moat
/// or a Lighthouse keeps it off.
const REACHES: [CardId; 10] = [
    id::WITCH,
    id::MILITIA,
    id::BUREAUCRAT,
    id::SEA_WITCH,
    id::SWAMP_HAG,
    id::ENCHANTRESS,
    id::SAMURAI,
    id::HAUNTED_WOODS,
    id::CORSAIR,
    id::FRIGATE,
];

/// The cards whose plays each leave an effect that waits for an event, and Road Network, whose
/// purchase does.
pub(super) const WAITING: [CardId; 7] =
    [id::MONKEY, id::HAUNTED_WOODS, id::CORSAIR, id::FRIGATE, id::ABUNDANCE, id::SECLUDED_SHRINE, id::ROAD_NETWORK];
const MONKEY: usize = 0;
const WOODS: usize = 1;
const CORSAIR: usize = 2;
const FRIGATE: usize = 3;
const ABUNDANCE: usize = 4;
const SHRINE: usize = 5;
const NETWORK: usize = 6;

/// The cards after whose play its player is one no Attack of the other affects.
const SHIELDS: [CardId; 2] = [id::LIGHTHOUSE, id::GUARDIAN];

/// Games with one of the cards, and what they did. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lasting {
    pub games: u64,
    /// Curses the purchases brought, and the most of one purchase.
    pub curses: u64,
    pub most: u64,
    /// Plays of the cards of `REACHES` that Lighthouse kept off.
    pub kept_off: u64,
    /// First Actions replaced, and those of them for which a Way was used.
    pub replaced: u64,
    pub ways: u64,
    /// How often each effect of `WAITING` acted at an event.
    pub acted: [u64; WAITING.len()],
}

impl Lasting {
    pub(super) fn absorb(&mut self, later: &Lasting) {
        let Lasting { games, curses, most, kept_off, replaced, ways, acted } = *later;
        self.games += games;
        self.curses += curses;
        self.most = self.most.max(most);
        self.kept_off += kept_off;
        self.replaced += replaced;
        self.ways += ways;
        self.acted.iter_mut().zip(acted).for_each(|(n, m)| *n += m);
    }
}

/// The effects of `WAITING` that wait until they act, also through their player's next turns.
const UNTIL_USED: [CardId; 3] = [id::ABUNDANCE, id::SECLUDED_SHRINE, id::ROAD_NETWORK];

/// What one play or purchase keeps up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    player: Player,
    card: CardId,
    /// How many times.
    n: u64,
    /// The card in play that repeated the play.
    by: Option<PlayRef>,
    /// Repeated by a card that is not in play: it goes as the turn ends
    /// (`docs/rules/cards/seaside.md`, the errata of February 2025).
    lost: bool,
}

/// What the plays of both players keep up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Upheld(Vec<Held>);

impl Upheld {
    fn count(&self, p: Player, card: CardId) -> u64 {
        self.0.iter().filter(|h| (h.player, h.card) == (p, card)).map(|h| h.n).sum()
    }

    fn any(&self, p: Player, card: CardId) -> bool {
        self.count(p, card) > 0
    }

    /// No Attack of the other player affects `p`.
    fn shields(&self, p: Player) -> bool {
        SHIELDS.iter().any(|&c| self.any(p, c))
    }

    /// The effects of `card` that the next event of `p`'s uses up.
    fn use_up(&mut self, p: Player, card: CardId) -> u64 {
        let n = self.count(p, card);
        self.0.retain(|h| (h.player, h.card) != (p, card));
        n
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct LastingRecord {
    pub(super) counts: Lasting,
    holds: Upheld,
    /// The latest play while a Moat or a Way can still undo it: its player, and what stood before.
    latest: Option<(Player, Upheld, usize)>,
    /// The turn's player has played an Action in the turn.
    acted: bool,
    /// The first Action of the turn was due to be replaced; the first answer of the turn's Way
    /// choices, and how many of its answers named Enchantress.
    charmed: bool,
    /// `counts` has it.
    counted: bool,
    first_answer: Option<Choice>,
    answers: u64,
    /// The card bought, until its gain shows.
    paid: Option<CardId>,
    /// A purchase is under way: the Curses it owes, those its player picked, which may be gains
    /// (Haggler) or not (a Hex that puts one on the deck), and those gained.
    buying: bool,
    owed: u64,
    picked: u64,
    gained: u64,
    /// What the latest purchase owed, once it is settled.
    brought: u64,
    /// The Attacks of `REACHES` that must reach the other player, and those that did.
    due: Vec<CardId>,
    reached: Vec<CardId>,
    /// The effects of `WAITING` that the events of the game were due to start so far, and those the
    /// answers took. Of Haunted Woods and Frigate, which act only on a hand they find, nothing is due.
    called_for: [u64; WAITING.len()],
    taken: [u64; WAITING.len()],
    /// The turn's player has played a Silver or a Gold in the turn.
    metal: bool,
    /// The latest purchase is due to clear its buyer's hand by a Haunted Woods.
    haunted: bool,
    /// An Action of the turn's player has been played since the last decision of a phase.
    resolved: bool,
    /// Plays to come, repeated by a card that is not in play: the lasting part of one of these
    /// cards is lost, another Attack is made as ever.
    lost: Option<(CardId, u8)>,
    repeats: Repeats,
    /// The cards that repeated plays of the turn and have left play: when the turn ends, what those plays
    /// kept up is over.
    gone: Vec<PlayRef>,
    /// The cards Specialists picked and have not yet asked about, the latest last.
    once: Vec<CardId>,
    wrong: Option<String>,
}

impl LastingRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<LastingRecord> {
        [id::SWAMP_HAG, id::LIGHTHOUSE, id::ENCHANTRESS, id::GUARDIAN]
            .iter()
            .chain(&WAITING)
            .any(|&c| s.slot_of(c).is_some() || super::has_landscape(s, c))
            .then(|| LastingRecord { counts: Lasting { games: 1, ..Default::default() }, ..Default::default() })
    }

    /// The Curses the latest purchase owes its player by Swamp Hag, once its gain has shown.
    pub(super) fn curses(&self) -> u64 {
        self.owed.max(self.brought)
    }

    /// A choice, the run loop's own too, asked in `at`.
    pub(super) fn see(&mut self, at: &Asked, d: Decision, c: Choice) {
        self.repeats.see(at.play, d, c);
        let in_place = at.play.is_some_and(|me| me.in_play().is_none());
        let Choice::Card(card) = c else {
            if let (Asker::Card(id::SPECIALIST), 2, Choice::Mode(m)) = (d.kind.asker, d.kind.step, c) {
                let again = self.once.pop().filter(|_| m == 0 && in_place);
                self.lost = again.map(|card| (card, 1)).or(self.lost);
            }
            if matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 2 {
                self.first_answer.get_or_insert(c);
            }
            return;
        };
        if let (Asker::Turn(_), 1, Some(i)) = (d.kind.asker, d.kind.step, WAITING.iter().position(|&w| w == card)) {
            let event = match i {
                CORSAIR => When::Played,
                FRIGATE => When::ActionResolved,
                _ => When::Gain,
            };
            self.taken[i] += u64::from(at.window == Some(event));
            self.counts.acted[i] = self.taken[i];
            self.haunted &= i != WOODS || at.window != Some(event);
        }
        match (d.kind.asker, d.kind.step) {
            (Asker::Turn(Phase::Buy), 0) if !is_landscape(card) => {
                (self.paid, self.buying, self.brought) = (Some(card), true, 0);
            }
            (Asker::Turn(_), 1) if card == id::MOAT => self.undo(d.subject.other()),
            (Asker::Turn(_), 2) => {
                self.first_answer.get_or_insert(c);
                self.answers += u64::from(card == id::ENCHANTRESS);
                self.undo(d.subject);
            }
            (Asker::Card(by @ (id::THRONE_ROOM | id::CROWN | id::KINGS_COURT)), 0) if in_place => {
                self.lost = Some((card, if by == id::KINGS_COURT { 2 } else { 1 }));
            }
            (Asker::Card(id::SPECIALIST), 0) => self.once.push(card),
            (Asker::Card(_), _) if card == id::CURSE => self.picked += u64::from(self.buying),
            _ => {}
        }
    }

    /// The latest play, `p`'s, does nothing of its own to the other player.
    fn undo(&mut self, p: Player) {
        if let Some((_, holds, due)) = self.latest.take_if(|l| l.0 == p) {
            // What the other player had waiting may have acted since, in the window that answers the play.
            self.holds.0.retain(|h| h.player != p);
            self.holds.0.extend(holds.0.into_iter().filter(|h| h.player == p));
            self.due.truncate(due);
        }
    }

    fn played(&mut self, s: &State, p: Player, card: CardId, how: Play, by: Option<PlayRef>) {
        let types = s.slot_of(card).map_or(Types::default(), |k| s.types_of(k));
        let other = p.other();
        self.latest = None;
        if p == s.turn.player && [id::SILVER, id::GOLD].contains(&card) && !std::mem::replace(&mut self.metal, true) {
            self.called_for[CORSAIR] += u64::from(self.holds.any(other, id::CORSAIR));
        }
        self.resolved |= p == s.turn.player && types.has(Types::ACTION);
        if p == s.turn.player && types.has(Types::ACTION) && !std::mem::replace(&mut self.acted, true) {
            self.charmed = self.holds.any(other, id::ENCHANTRESS);
            if self.charmed {
                return;
            }
        }
        let times = 1 + u64::from(reckless_pile(s) == Some(card));
        let held = Held { player: p, card, n: times, by, lost: false };
        if let Some((_, n)) = self.lost.as_mut().filter(|l| l.0 == card && how == Play::Again && l.1 > 0) {
            *n -= 1;
            let lasting = [
                id::SWAMP_HAG,
                id::LIGHTHOUSE,
                id::GUARDIAN,
                id::ENCHANTRESS,
                id::HAUNTED_WOODS,
                id::CORSAIR,
                id::FRIGATE,
            ];
            if lasting.contains(&card) {
                return;
            }
            if WAITING.contains(&card) {
                self.latest = Some((p, self.holds.clone(), self.due.len()));
                self.holds.0.push(Held { lost: true, ..held });
                return;
            }
        }
        self.latest = Some((p, self.holds.clone(), self.due.len()));
        let lasts =
            WAITING.contains(&card) || SHIELDS.contains(&card) || [id::SWAMP_HAG, id::ENCHANTRESS].contains(&card);
        if lasts && !REACHES.contains(&card) {
            self.holds.0.push(held);
        }
        if !REACHES.contains(&card) {
            return;
        }
        if self.holds.shields(other) {
            self.counts.kept_off += 1;
            return;
        }
        self.due.extend(std::iter::repeat_n(card, times as usize));
        if lasts {
            self.holds.0.push(held);
        }
    }

    /// The entries of the log. `beside`: the places among them of what came beside the card in play: the
    /// Curse a Hex or a Boon gives in a purchase (Plague) is not the purchase's, and is a gain. `after`: the
    /// state the step ended in.
    fn read(
        &mut self,
        (s, after): (&State, &State),
        log: &[Entry],
        beside: impl Fn(usize) -> bool,
        mut called: Option<CardId>,
    ) {
        for (i, e) in log.iter().enumerate() {
            let by = match self.repeats.read(after, e) {
                Told::Repeated(by) => Some(by),
                Told::Gone(hosts) => {
                    self.gone.extend(hosts);
                    None
                }
                Told::Nothing => None,
            };
            match e {
                // A card called from the Tavern mat shows as played and is not.
                Entry::Played { card, .. } if called == Some(*card) => called = None,
                Entry::Played { player, card, how } => self.played(s, *player, *card, *how, by),
                Entry::Bought { player, event: card @ id::ROAD_NETWORK } => {
                    self.holds.0.push(Held { player: *player, card: *card, n: 1, by: None, lost: false });
                }
                // Cards drawn after the Haunted Woods are there again.
                Entry::Moved { player, verb: Verb::Draw, .. } if *player == s.turn.player => self.haunted = false,
                Entry::Moved { player, verb: Verb::GainFromTrash, cards, .. } => {
                    cards.iter().for_each(|&card| self.gained_by(s, *player, card));
                }
                Entry::Moved { player, verb: Verb::Gain, cards, .. } => {
                    let mine = *player == s.turn.player;
                    for card in cards {
                        self.gained_by(s, *player, *card);
                        if beside(i) {
                            continue;
                        }
                        self.haunted |=
                            mine && self.paid == Some(*card) && self.holds.any(player.other(), id::HAUNTED_WOODS);
                        // What the possessor gains in the turn is not bought by its gainer (Q-0102).
                        if self.paid == Some(*card) {
                            self.paid = None;
                            self.owed += if mine { self.holds.count(player.other(), id::SWAMP_HAG) } else { 0 };
                        } else if mine && *card == id::CURSE && self.buying {
                            self.gained += 1;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// What waits for a gain of `p`'s.
    fn gained_by(&mut self, s: &State, p: Player, card: CardId) {
        let types = s.slot_of(card).map_or(Types::default(), |k| s.types_of(k));
        self.called_for[MONKEY] += self.holds.count(p.other(), id::MONKEY);
        if types.has(Types::VICTORY) {
            self.called_for[NETWORK] += self.holds.count(p.other(), id::ROAD_NETWORK);
        }
        if types.has(Types::ACTION) {
            self.called_for[ABUNDANCE] += self.holds.use_up(p, id::ABUNDANCE);
        }
        if types.has(Types::TREASURE) {
            self.called_for[SHRINE] += self.holds.use_up(p, id::SECLUDED_SHRINE);
        }
    }

    /// Nothing is under way: what the events were due to start has been taken, no more and no less.
    fn waiting_differs(&mut self, before: &State, s: &State) -> Option<String> {
        for i in [MONKEY, CORSAIR, ABUNDANCE, SHRINE, NETWORK] {
            let (taken, due) = (self.taken[i], self.called_for[i]);
            if taken != due {
                return Some(format!("{} acted {taken} times in the game so far, {due} due", WAITING[i].name()));
            }
        }
        let p = s.turn.player;
        let same_turn = s.turn.number == before.turn.number;
        let hand = s.size(Loc::Hand(p));
        if std::mem::take(&mut self.haunted) && same_turn && hand > 0 {
            return Some(format!("{hand} cards in hand after a purchase under Haunted Woods"));
        }
        let resolved =
            std::mem::take(&mut self.resolved) && same_turn && matches!(s.turn.phase, Phase::Action | Phase::Treasure);
        if resolved && self.holds.any(p.other(), id::FRIGATE) && hand > 4 {
            return Some(format!("{hand} cards in hand after an Action under Frigate"));
        }
        None
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`, `own` of them
    /// before the latest of the turns `started` in it, with what came `beside`. `hits`: the players Attacks reached.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        (log, own): (&[Entry], usize),
        beside: &Beside,
        started: &[Started],
        hits: &[(CardId, Player, bool)],
    ) -> Option<String> {
        for &(card, victim, _) in hits {
            if self.holds.shields(victim) {
                self.wrong = Some(format!("{} reached {victim:?} under a Lighthouse", card.name()));
            }
            if REACHES.contains(&card) {
                self.reached.push(card);
            }
        }
        let called = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 1, Choice::Card(k)) if s.slot_of(k).is_some_and(|k| s.types_of(k).has(Types::RESERVE)) => {
                Some(k)
            }
            (Asker::Turn(_), 1, Choice::Card(id::ESTATE)) => Some(id::ESTATE),
            _ => None,
        };
        let over = !started.is_empty() || s.status().over().is_some();
        let of_turn = if started.is_empty() { log } else { &log[..own] };
        self.read((before, s), of_turn, |i| beside.taken.contains(&i), called);
        let settled =
            |s: &State| s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        let mut wrong = self.wrong.take();
        if over || settled(s) {
            wrong = wrong.or_else(|| self.settle(before, s));
        }
        for t in started {
            self.holds.0.retain(|h| h.player != t.player || UNTIL_USED.contains(&h.card));
        }
        if !started.is_empty() {
            let gone = std::mem::take(&mut self.gone);
            self.holds.0.retain(|h| !h.lost && h.by.is_none_or(|by| !gone.contains(&by)));
            self.repeats.turn_started();
            (self.acted, self.charmed, self.counted) = (false, false, false);
            (self.first_answer, self.answers) = (None, 0);
            (self.latest, self.lost) = (None, None);
            (self.metal, self.haunted, self.resolved) = (false, false, false);
            self.read((s, s), &log[own..], |i| beside.taken.contains(&(own + i)), None);
        }
        let same_turn = started.is_empty() && settled(s) && s.turn.phase == before.turn.phase;
        // Asked by the turn: a card can offer Enchantress in a step of the same number (Swindler).
        let answered = matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 2));
        // Practice plays the card again in the same step, and that play follows its instructions.
        let again = log.iter().any(|e| matches!(e, Entry::Played { .. }));
        let replaced = same_turn && answered && !again && c == Choice::Card(id::ENCHANTRESS);
        if settled(s) {
            wrong = wrong.or_else(|| self.table_differs(s)).or_else(|| self.waiting_differs(before, s));
        }
        wrong.or_else(|| if replaced { gave_differs(before, s, beside.cut) } else { None })
    }

    /// Everything the plays and the purchase so far started is done.
    fn settle(&mut self, before: &State, s: &State) -> Option<String> {
        let (mut due, mut reached) = (std::mem::take(&mut self.due), std::mem::take(&mut self.reached));
        due.sort();
        reached.sort();
        let (owed, picked, gained) =
            (std::mem::take(&mut self.owed), std::mem::take(&mut self.picked), std::mem::take(&mut self.gained));
        (self.paid, self.buying, self.latest) = (None, false, None);
        self.brought = self.brought.max(owed);
        self.counts.curses += owed.min(gained);
        self.counts.most = self.counts.most.max(owed.min(gained));
        let names = |v: &[CardId]| v.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ");
        if due != reached {
            return Some(format!("the Attacks {} reached the other player, {} due", names(&reached), names(&due)));
        }
        let left = s.slot_of(id::CURSE).is_some_and(|k| s.count(Loc::Supply, k) > 0);
        if gained > owed + picked || gained < owed && left {
            return Some(format!("a purchase brought {gained} Curses, {owed} owed by Swamp Hag and {picked} picked"));
        }
        let own_way = matches!(self.first_answer, Some(Choice::Card(way)) if way != id::ENCHANTRESS);
        if self.answers != u64::from(self.charmed && !own_way) {
            let (n, due) = (self.answers, self.charmed);
            return Some(format!("Enchantress replaced {n} plays of the turn; the first Action was due: {due}"));
        }
        if self.charmed && s.turn.number == before.turn.number && !std::mem::replace(&mut self.counted, true) {
            self.counts.replaced += 1;
            self.counts.ways += u64::from(own_way);
        }
        None
    }

    /// The table holds what the plays say.
    fn table_differs(&self, s: &State) -> Option<String> {
        let entries = s.pending.entries();
        let has = [Player::P0, Player::P1].map(|p| {
            let of = |c: CardId, when: When| {
                let named = move |e: &&crate::state::Listener| e.frame.is_some_and(|f| f.card() == Some(c));
                entries.iter().filter(move |e| e.player == p && e.when == when).filter(named)
            };
            let hags = of(id::SWAMP_HAG, When::Gain).map(|e| u64::from(e.count)).sum::<u64>();
            let charm = of(id::ENCHANTRESS, When::Instructions).any(|e| e.policy.uses == Uses::Standing);
            (hags, s.pending.unaffected_by(p.other(), p), charm)
        });
        let holds = &self.holds;
        let want = [Player::P0, Player::P1]
            .map(|p| (holds.count(p, id::SWAMP_HAG), holds.shields(p), holds.any(p, id::ENCHANTRESS)));
        if has != want {
            return Some(format!("{has:?} last for the players (Curses, unaffected, first Action), {want:?} due"));
        }
        [Player::P0, Player::P1].into_iter().find_map(|p| {
            let held = WAITING.map(|c| {
                let its = |e: &&crate::state::Listener| {
                    e.player == p && e.when != When::StartOfTurn && e.frame.is_some_and(|f| f.card() == Some(c))
                };
                entries.iter().filter(its).map(|e| u64::from(e.count)).sum::<u64>()
            });
            let want = WAITING.map(|c| self.holds.count(p, c));
            let names = WAITING.map(CardId::name);
            (held != want).then(|| format!("{held:?} of {names:?} wait for {p:?}, {want:?} by the plays"))
        })
    }
}

/// A replaced play gives one Action and one card, and nothing else; then a Frigate has `cut` the hand.
fn gave_differs(before: &State, s: &State, cut: [u16; Player::COUNT]) -> Option<String> {
    let p = before.turn.player;
    let there = before.size(Loc::Deck(p)) + before.size(Loc::Discard(p)) > 0 && !before.has_minus_card(p);
    let want = (before.turn.actions + 1, before.turn.coins, before.size(Loc::Hand(p)) + u16::from(there));
    let has = (s.turn.actions, s.turn.coins, s.size(Loc::Hand(p)) + cut[p.index()]);
    (has != want).then(|| format!("a play replaced by Enchantress left {has:?} Actions, coins and cards, {want:?} due"))
}

#[cfg(test)]
mod tests {
    use super::super::kit::*;
    use super::super::{run, Agent, Config, Watched};
    use super::*;
    use crate::frame::Steps;
    use crate::state::State;
    use crate::view::Journal;

    /// One step of `g`, judged; `after` changes the state it ended in, as an engine that is wrong would.
    fn judged(g: &mut Game, r: &mut LastingRecord, c: Choice, after: impl FnOnce(&mut State)) -> Option<String> {
        let (before, d) = (g.s, g.s.decision().expect("a decision"));
        let mut steps = Steps::measuring();
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        r.see(&Asked::of(&before), d, c);
        g.s.step_with(c, &mut watched, &mut steps).expect("a legal choice");
        g.rng = watched.inner;
        after(&mut g.s);
        for a in steps.take_auto() {
            r.see(&Asked::by_itself(&a), a.decision, a.choice);
        }
        let log = watched.journal.in_order_seen_by(P0);
        let started = steps.take_started();
        let own = log.len() - if started.is_empty() { 0 } else { watched.journal.latest_turn_seen_by(P0).len() };
        r.differs(&before, &g.s, (d, c), (&log, own), &Beside::default(), &started, &steps.take_hits())
    }

    /// Plays `c` and stops until the next turn, with nothing to report.
    fn turn(g: &mut Game, r: &mut LastingRecord, cards: &[CardId]) {
        let number = g.turn().2;
        for &c in cards {
            assert_eq!(judged(g, r, card(c), |_| ()), None, "{}", c.name());
        }
        while g.turn().2 == number {
            assert_eq!(judged(g, r, Choice::Stop, |_| ()), None);
        }
    }

    fn game(theirs: &[CardId]) -> (Game, LastingRecord) {
        let mut g = Game::new(&["Swamp Hag", "Lighthouse", "Enchantress", "Witch", "Festival"]);
        g.arrange(P0, theirs, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.set_actions(theirs.len() as u8);
        let r = LastingRecord::of(&g.s).expect("a game with the cards");
        (g, r)
    }

    fn says(found: Option<String>, what: &str) {
        assert!(found.as_ref().is_some_and(|f| f.contains(what)), "{found:?}, not {what}");
    }

    /// A Curse that does not come, one that comes twice; an Attack that reaches a player under a
    /// Lighthouse, and one that reaches nobody; a first Action that is not replaced, and a second that
    /// is. Each is an engine whose table has lost an entry, or holds one no play made.
    #[test]
    fn the_record_reports_an_effect_that_does_not_happen_and_one_that_happens_twice() {
        type Plant = fn(&mut State);
        let lose: Plant = |s| s.pending.retain(|e| e.when == When::StartOfTurn);
        let twice: Plant = |s| {
            let e = *s.pending.entries().iter().find(|e| e.when == When::Gain).expect("a Swamp Hag's");
            s.pending.add(e.player, e.when, e.policy, None, e.frame);
        };
        let nothing: Plant = |_| ();
        let cases: [(CardId, Plant, Plant, &[CardId], &str); 6] = [
            (id::SWAMP_HAG, nothing, nothing, &[id::COPPER], ""),
            (id::SWAMP_HAG, lose, nothing, &[id::COPPER], "0 Curses, 1 owed"),
            (id::SWAMP_HAG, twice, nothing, &[id::COPPER], "2 Curses, 1 owed"),
            (id::LIGHTHOUSE, lose, nothing, &[id::WITCH], "Witch reached Player(0) under"),
            (id::ENCHANTRESS, lose, nothing, &[id::FESTIVAL], "replaced 0 plays"),
            (id::ENCHANTRESS, nothing, |s| s.turn.flags = 0, &[id::FESTIVAL, id::FESTIVAL], "replaced 2 plays"),
        ];
        for (theirs, plant, between, mine, what) in cases {
            let (mut g, mut r) = game(&[theirs]);
            turn(&mut g, &mut r, &[theirs]);
            let hand = [mine, &[id::GOLD]].concat();
            g.arrange(P1, &hand, &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            plant(&mut g.s);
            let mut found = None;
            if mine[0] == id::COPPER {
                g.until(P1, Phase::Buy);
            }
            for &c in mine {
                found = found.or(judged(&mut g, &mut r, card(c), between));
            }
            if what.is_empty() {
                assert_eq!(found, None);
            } else {
                says(found, what);
            }
        }
        // The table alone, at once.
        let (mut g, mut r) = game(&[id::SWAMP_HAG]);
        says(judged(&mut g, &mut r, card(id::SWAMP_HAG), lose), "last for the players");
        let (mut g, mut r) = game(&[id::WITCH]);
        assert_eq!(judged(&mut g, &mut r, card(id::WITCH), nothing), None);
        r.due.push(id::WITCH);
        says(judged(&mut g, &mut r, Choice::Stop, nothing), "Attacks  reached the other player, Witch due");
    }

    /// The effects that wait for an event, on an engine that has forgotten the entry as the event comes:
    /// each is missed by what did not happen, the table being whole again after the step.
    #[test]
    fn the_record_reports_an_event_that_nothing_answers() {
        let [silver, copper, estate] = [id::SILVER, id::COPPER, id::ESTATE];
        let cases: [(CardId, &[CardId], &[CardId], &[CardId], &str); 7] = [
            (id::MONKEY, &[], &[silver], &[silver, copper], "Monkey acted 0"),
            (id::ROAD_NETWORK, &[id::GOLD, id::GOLD], &[silver], &[silver, estate], "Road Network acted 0"),
            (id::CORSAIR, &[], &[silver], &[silver], "Corsair acted 0"),
            (id::HAUNTED_WOODS, &[], &[silver, estate], &[silver, copper], "a purchase under Haunted Woods"),
            (
                id::FRIGATE,
                &[],
                &[id::FESTIVAL, copper, copper, copper, copper, copper],
                &[id::FESTIVAL],
                "under Frigate",
            ),
            (id::ABUNDANCE, &[id::GOLD], &[], &[id::GOLD, id::VILLAGE], "Abundance acted 0"),
            (id::SECLUDED_SHRINE, &[id::GOLD, estate], &[], &[id::GOLD, silver], "Secluded Shrine acted 0"),
        ];
        for (card_of, more, theirs, script, what) in cases {
            for forgets in [false, true] {
                let piles = ["Monkey", "Corsair", "Haunted Woods", "Frigate", "Abundance", "Secluded Shrine"];
                let mut g = Game::traits(&[&piles[..], &["Festival", "Village"]].concat(), &["Road Network"], &[]);
                let bought = card_of == id::ROAD_NETWORK;
                let own = if bought { more.to_vec() } else { [&[card_of], more].concat() };
                g.arrange(P0, &own, &[id::COPPER; 10], &[], &[]);
                g.arrange(P1, theirs, &[id::COPPER; 10], &[], &[]);
                g.action_phase();
                let mut r = LastingRecord::of(&g.s).expect("a game with the cards");
                let mut left = [if bought { more } else { &[] }, &[card_of], script].concat();
                left.reverse();
                let mut found = None;
                while let Some(c) = left.pop() {
                    while !g.legal().contains(&card(c)) {
                        found = found.or(judged(&mut g, &mut r, Choice::Stop, |_| ()));
                    }
                    if !left.is_empty() {
                        found = found.or(judged(&mut g, &mut r, card(c), |_| ()));
                        continue;
                    }
                    assert_eq!(found, None, "{what}: before the event");
                    if g.asks().is_some_and(|a| a.1 == Asker::Turn(Phase::Buy)) {
                        g.set_buys(2);
                    }
                    let whole = g.s.pending;
                    if forgets {
                        g.s.pending.retain(|e| e.when == When::StartOfTurn);
                    }
                    let used_up = [id::ABUNDANCE, id::SECLUDED_SHRINE].contains(&card_of);
                    found = judged(&mut g, &mut r, card(c), |s| {
                        if forgets && !used_up {
                            s.pending = whole;
                        }
                    });
                }
                match forgets {
                    true => says(found, what),
                    false => assert_eq!(found, None, "{what}"),
                }
            }
        }
    }

    /// `replaced`, which the other records go by: the first Action alone, only while she stands, and no
    /// card called from the Tavern mat, which shows as played too.
    #[test]
    fn only_the_first_action_of_a_charmed_turn_is_replaced() {
        for (theirs, want) in [(id::ENCHANTRESS, [Some(0), None]), (id::WITCH, [None, None])] {
            let (mut g, mut r) = game(&[theirs]);
            turn(&mut g, &mut r, &[theirs]);
            g.arrange(P1, &[id::FESTIVAL, id::FESTIVAL], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            let found = want.map(|_| {
                let (before, d, c) = (g.s, g.s.decision().expect("an Action"), card(id::FESTIVAL));
                g.play(id::FESTIVAL);
                let log = [Entry::Played { player: P1, card: id::FESTIVAL, how: Play::Entered }];
                super::super::replaced(&before, &g.s, (d, c), (&log, 1))
            });
            assert_eq!(found, want, "{}", theirs.name());
        }
        // The call of a turn's start, and the first Action after it in the same step.
        let (mut g, mut r) = game(&[id::ENCHANTRESS]);
        turn(&mut g, &mut r, &[id::ENCHANTRESS]);
        let kind = crate::decision::DecisionKind { asker: Asker::Turn(Phase::Start), step: 1 };
        let d = Decision { kind, ..g.s.decision().expect("a decision") };
        let shown = |card| Entry::Played { player: P1, card, how: Play::Entered };
        let log = [shown(id::WITCH), shown(id::FESTIVAL)];
        assert_eq!(super::super::replaced(&g.s, &g.s, (d, card(id::WITCH)), (&log, 2)), Some(1));
    }

    /// Games of a small pool with the three cards and what meets them.
    #[test]
    fn selfcheck_runs_clean_with_the_lasting_effects() {
        const POOL: [&str; 14] = [
            "Swamp Hag",
            "Lighthouse",
            "Enchantress",
            "Witch",
            "Militia",
            "Moat",
            "Throne Room",
            "Royal Carriage",
            "Band of Misfits",
            "Possession",
            "Outpost",
            "Haggler",
            "Village",
            "Festival",
        ];
        let mut all = Lasting::default();
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 70, agent, turn_cap: 400, pool: &POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            all.absorb(&r.lasting);
        }
        let Lasting { curses, most, kept_off, replaced, .. } = all;
        assert!(curses > 50 && most > 1 && kept_off > 20 && replaced > 50, "{all:?}");
    }

    /// A purchase of Lost City under a Swamp Hag: its player says which of the Curse and the draw
    /// comes first.
    #[test]
    fn a_lost_city_may_draw_after_the_curse() {
        const POOL: [&str; 4] = ["Swamp Hag", "Lost City", "Village", "Festival"];
        let mut curses = 0;
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 100, seed: 71, agent, turn_cap: 400, pool: &POOL });
            assert_eq!(r.failures(), 0, "{r}");
            curses += r.lasting.curses;
        }
        assert!(curses > 50, "{curses}");
    }
}
