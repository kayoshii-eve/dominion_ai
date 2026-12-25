//! The self-check's own count of the Loots: how many are left and which came out, against the gains,
//! the plays and the returns; what each player knows of the pile; and each Loot's effect once a play.
//! Written from `docs/rules/cards/plunder.md`: it reads the moves and plays of the log, the choices
//! and the counts of zones. What Amphora, Endless Chalice and Figurehead owe a later turn is `OwedRecord`'s;
//! what Insignia asks about each gain is `MovedBRecord`'s.

use super::{asks_way, has_landscape, shielded, turn_goes_on};
use crate::decision::{Asker, Choice, Decision};
use crate::frame::{Frame, Started};
use crate::ids::{id, info, CardId, Player, Slot, Types};
use crate::setup::LOOTS;
use crate::state::State;
use crate::turn::{EngineFrame, Phase, TurnKind, When};
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

const PLAYERS: [Player; Player::COUNT] = [Player::P0, Player::P1];
const COPIES: u8 = 2;

/// The coins and Buys a play gives before anything it asks. A card out of the list leaves its step's
/// coins unjudged: another record counts them, or a question decides them.
const GIVES: [(CardId, u16, u8); 19] = [
    (id::AMPHORA, 0, 0),
    (id::DOUBLOONS, 3, 0),
    (id::ENDLESS_CHALICE, 1, 1),
    (id::FIGUREHEAD, 3, 0),
    (id::HAMMER, 3, 0),
    (id::INSIGNIA, 3, 0),
    (id::JEWELS, 3, 1),
    (id::ORB, 0, 0),
    (id::PRIZE_GOAT, 3, 1),
    (id::PUZZLE_BOX, 3, 1),
    (id::SEXTANT, 3, 1),
    (id::SHIELD, 3, 1),
    (id::SPELL_SCROLL, 0, 0),
    (id::STAFF, 3, 1),
    (id::SWORD, 3, 1),
    (id::JEWELLED_EGG, 1, 1),
    (id::COPPER, 1, 0),
    (id::GOLD, 3, 0),
    (id::PLATINUM, 5, 0),
];

/// The Loots that ask one question a play, and the pause that asks it.
const ASKS: [(CardId, u8); 6] = [
    (id::AMPHORA, 0),
    (id::HAMMER, 0),
    (id::ORB, 0),
    (id::PRIZE_GOAT, 0),
    (id::STAFF, 0),
    // Once the Spell Scroll has trashed itself.
    (id::SPELL_SCROLL, 1),
];

/// The picks whose card is then played: Orb's from the discard pile, the Spell Scroll's of the card
/// gained, Staff's from the hand.
const PLAYS: [(CardId, u8); 3] = [(id::ORB, 1), (id::SPELL_SCROLL, 3), (id::STAFF, 0)];

const TRASHES: [Verb; 4] = [Verb::Trash, Verb::TrashFromDeck, Verb::TrashTogether, Verb::TrashThis];

/// Games with Loots, and what the record judged in them. Printed only when a game had them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loots {
    pub games: u64,
    pub gained: u64,
    pub put_back: u64,
    /// Plays of Loots; steps whose coins and Buys were judged; questions.
    pub plays: u64,
    pub paid: u64,
    pub asked: u64,
}

impl Loots {
    pub(super) fn absorb(&mut self, later: &Loots) {
        let Loots { games, gained, put_back, plays, paid, asked } = *later;
        self.games += games;
        self.gained += gained;
        self.put_back += put_back;
        self.plays += plays;
        self.paid += paid;
        self.asked += asked;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct LootRecord {
    pub(super) counts: Loots,
    /// The copies of each Loot not seen since setup, in the order of `LOOTS`.
    unseen: [u8; LOOTS.len()],
    /// The cards put back, from the bottom up: `returned[..known]`, places in `LOOTS`.
    returned: [u8; 2 * LOOTS.len()],
    known: usize,
    /// Loots the trashed Jewelled Eggs and Lootings bought have still to bring.
    due: usize,
    /// Golds the Doubloons gained have still to bring.
    golds: usize,
    /// Questions open and answered in the step, by place in `ASKS`.
    open: [i32; ASKS.len()],
    answered: [i32; ASKS.len()],
    /// The coins and Buys of an Attack to which the other player may still react.
    unpaid: (u16, u8),
    /// Swords whose attack has neither reached the other player nor been warded off.
    swords: i32,
    /// The hand a Sword found, and what it has discarded of it.
    cut: Option<(Player, u16, u16)>,
    /// The player whose Shield answers the Attack last played.
    warded: Option<Player>,
}

/// One step as the record reads it.
#[derive(Clone, Copy)]
pub(super) struct Step<'a> {
    pub(super) before: &'a State,
    pub(super) s: &'a State,
    pub(super) d: Decision,
    pub(super) c: Choice,
    /// The acts of the step, `own` of them before the latest of the turns `started` in it.
    pub(super) log: &'a [Entry],
    pub(super) own: usize,
    pub(super) started: &'a [Started],
    pub(super) hits: &'a [(CardId, Player, bool)],
}

fn place(c: CardId) -> Option<usize> {
    LOOTS.iter().position(|&l| l == c)
}

fn count_of(cards: &[CardId], c: CardId) -> usize {
    cards.iter().filter(|&&x| x == c).count()
}

/// The turn's player, or nobody, is at a decision of the turn itself: every effect has resolved.
fn resolved(s: &State) -> bool {
    s.decision().is_none_or(|d| d.kind.step == 0 && matches!(d.kind.asker, Asker::Turn(_)))
}

/// A player's hand or the Supply holds a card for which `fits`.
fn any(s: &State, at: Loc, fits: impl Fn(Slot) -> bool) -> bool {
    s.kinds.slots().any(|k| s.count(at, k) > 0 && fits(k))
}

/// Cards of `c` out of the pile: in the trash and in the players' zones.
fn out(s: &State, c: CardId) -> usize {
    let Some(k) = s.slot_of(c) else { return 0 };
    let theirs: usize = PLAYERS.map(|p| usize::from(super::cards_of(s, p).get(k))).iter().sum();
    theirs + usize::from(s.count(Loc::Trash, k))
}

/// The Eggs in the trash and among a possessed player's, which come back at the turn's end.
fn trashed_eggs(s: &State) -> usize {
    let at = [Loc::Trash, Loc::PossessedTrash(Player::P0), Loc::PossessedTrash(Player::P1)];
    s.slot_of(id::JEWELLED_EGG).map_or(0, |k| at.iter().map(|&at| usize::from(s.count(at, k))).sum())
}

/// `None` for a card that costs a Potion or Debt.
fn coins(s: &State, c: CardId) -> Option<u8> {
    let cost = s.slot_of(c).map(|k| s.cost_of(k))?;
    (!cost.potion && cost.debt == 0).then_some(cost.coins)
}

impl LootRecord {
    pub(super) fn of(s: &State) -> Option<LootRecord> {
        s.slot_of(id::AMPHORA)?;
        let counts = Loots { games: 1, ..Default::default() };
        let mut r = LootRecord { counts, unseen: LOOTS.map(|c| COPIES - out(s, c) as u8), ..Default::default() };
        // A test can start with cards known on top.
        for i in s.observe(Player::P0).pile(id::AMPHORA).into_iter().rev().filter_map(place) {
            r.unseen[i] -= 1;
            r.returned[r.known] = i as u8;
            r.known += 1;
        }
        Some(r)
    }

    /// A choice, the run loop's own too.
    pub(super) fn see(&mut self, d: Decision, c: Choice) {
        let Asker::Card(by) = d.kind.asker else {
            if d.kind.step == 1 && c == Choice::Card(id::SHIELD) {
                self.warded = Some(d.subject);
            }
            // Either Reaction keeps the Attack off.
            self.swords -= i32::from(
                d.kind.step == 1 && self.swords > 0 && [Choice::Card(id::SHIELD), Choice::Card(id::MOAT)].contains(&c),
            );
            return;
        };
        if let Some(i) = ASKS.iter().position(|&a| a == (by, d.kind.step)) {
            self.answered[i] += 1;
            self.counts.asked += 1;
        }
    }

    /// The choices a Loot offers in `s` are those its text allows.
    pub(super) fn offered(s: &State, d: Decision, legal: &crate::decision::Legal) -> Option<String> {
        let (by, most) = match (d.kind.asker, d.kind.step) {
            (Asker::Card(id::HAMMER), 0) => (id::HAMMER, 4),
            (Asker::Card(id::SPELL_SCROLL), 1) => (id::SPELL_SCROLL, coins(s, id::SPELL_SCROLL)?.saturating_sub(1)),
            _ => return None,
        };
        let fits = |c: CardId| coins(s, c).is_some_and(|n| n <= most);
        let bad = |c: &Choice| !c.is_token_move(d.kind) && !matches!(c, Choice::Card(k) if fits(*k));
        let wrong = legal.as_slice().iter().find(|c| bad(c));
        wrong.map(|c| format!("{} offers {c:?}, at most {most} coins due", by.name()))
    }

    /// The first difference after `step`, whose choices `see` was told.
    pub(super) fn differs(&mut self, step: &Step) -> Option<String> {
        let answered = std::mem::take(&mut self.answered);
        let wrong = self.pile(step);
        let wrong = wrong.or(self.brought(step));
        let wrong = wrong.or(self.asked(step, answered));
        let wrong = wrong.or(self.paid(step));
        wrong.or(self.sextant(step)).or(self.attacks(step))
    }

    /// The pile's cards and what both players know of them: the count, what came out, and what was put
    /// back, which lies on top.
    fn pile(&mut self, &Step { before, s, log, .. }: &Step) -> Option<String> {
        let mut back = [0usize; LOOTS.len()];
        for (i, &c) in LOOTS.iter().enumerate() {
            let gained: usize = log
                .iter()
                .map(|e| match e {
                    Entry::Moved { verb: Verb::Gain, cards, .. } => count_of(cards, c),
                    _ => 0,
                })
                .sum();
            let (had, has) = (out(before, c), out(s, c));
            let Some(n) = (had + gained).checked_sub(has) else {
                return Some(format!("{} of the {} came out, {gained} gained", has - had, c.name()));
            };
            back[i] = n;
        }
        for e in log {
            let Entry::Moved { verb, cards, .. } = e else { continue };
            for i in cards.iter().filter_map(|&c| place(c)) {
                let c = LOOTS[i];
                match verb {
                    Verb::Gain if self.known > 0 => {
                        self.known -= 1;
                        let top = LOOTS[usize::from(self.returned[self.known])];
                        if top != c {
                            return Some(format!("{} gained from under the {} put back", c.name(), top.name()));
                        }
                    }
                    Verb::Gain if self.unseen[i] == 0 => return Some(format!("a third {} came out", c.name())),
                    Verb::Gain => self.unseen[i] -= 1,
                    Verb::LeavePlay if back[i] > 0 => {
                        back[i] -= 1;
                        self.returned[self.known] = i as u8;
                        self.known += 1;
                        self.counts.put_back += 1;
                    }
                    _ => {}
                }
                self.counts.gained += u64::from(*verb == Verb::Gain);
            }
        }
        if let Some(i) = back.iter().position(|&n| n > 0) {
            return Some(format!("{} went back to the pile and the log does not say so", LOOTS[i].name()));
        }
        let known: Vec<CardId> = self.returned[..self.known].iter().rev().map(|&i| LOOTS[usize::from(i)]).collect();
        let hidden: u8 = self.unseen.iter().sum();
        for p in PLAYERS {
            let seen = s.observe(p);
            let (n, mut of) = seen.face_down(id::AMPHORA);
            of.retain(|&(_, n)| n > 0);
            let mut want: Vec<_> = LOOTS.iter().copied().zip(self.unseen).filter(|&(_, n)| n > 0).collect();
            of.sort_unstable();
            want.sort_unstable();
            if seen.pile(id::AMPHORA) != known || n != hidden || of != want {
                let shown = seen.pile(id::AMPHORA);
                return Some(format!(
                    "{p:?} knows {shown:?} on top of {n} Loots out of {of:?}; {known:?} on {hidden} out of {want:?} due"
                ));
            }
        }
        None
    }

    /// A trashed Jewelled Egg and a Looting bring one Loot each, a gained Doubloons one Gold, and
    /// nothing else brings a Loot.
    fn brought(&mut self, &Step { before, s, c, log, started, .. }: &Step) -> Option<String> {
        let possessed = before.turn.kind == TurnKind::Possessed;
        let gainer = |p: Player| if possessed && p == before.turn.player { p.other() } else { p };
        let (mut owed, mut got) = ([0usize; Player::COUNT], [0usize; Player::COUNT]);
        let (mut eggs, mut taken, mut moved_on) = (0, 0, None);
        let (mut doubloons, mut golds, mut others) = (0, 0, false);
        for e in log {
            match e {
                Entry::Bought { player, event: id::LOOTING } => owed[gainer(*player).index()] += 1,
                Entry::Moved { player, verb, cards, .. } => {
                    let n = count_of(cards, id::JEWELLED_EGG);
                    if TRASHES.contains(verb) {
                        owed[gainer(*player).index()] += n;
                        eggs += n;
                    }
                    match verb {
                        Verb::GainFromTrash => taken += n,
                        Verb::TakeMoved if n > 0 => moved_on = Some(*player),
                        Verb::Gain => {
                            got[player.index()] += cards.iter().filter(|&&c| place(c).is_some()).count();
                            doubloons += count_of(cards, id::DOUBLOONS);
                            golds += count_of(cards, id::GOLD);
                            others |= cards.iter().any(|&c| c != id::GOLD && place(c).is_none());
                        }
                        Verb::Shuffle | Verb::Trash | Verb::Cleanup | Verb::Draw => {}
                        _ => others = true,
                    }
                }
                Entry::Played { .. } | Entry::Received { .. } => others = true,
                _ => {}
            }
        }
        // An Egg just gained that Watchtower trashed: the log says it was moved, the zones where to.
        if let (Some(p), true) = (moved_on, started.is_empty()) {
            let more = (trashed_eggs(s) + taken).saturating_sub(trashed_eggs(before) + eggs);
            owed[p.index()] += more;
        }
        let (owed_all, got_all) = (owed.iter().sum::<usize>(), got.iter().sum::<usize>());
        let due = self.due + owed_all;
        if got_all > due {
            return Some(format!("{got_all} Loots gained, {due} due"));
        }
        if self.due == 0 && started.is_empty() {
            if let Some(p) = PLAYERS.into_iter().find(|p| got[p.index()] > owed[p.index()]) {
                return Some(format!("{p:?} gained a Loot that is the other player's"));
            }
        }
        self.due = due - got_all;
        let left = self.known + usize::from(self.unseen.iter().sum::<u8>());
        self.due = if left == 0 { 0 } else { self.due };
        if resolved(s) && self.due > 0 {
            let due = std::mem::take(&mut self.due);
            return Some(format!("{due} Loots due and not gained, {left} in the pile"));
        }
        self.golds += doubloons;
        let supply = |s: &State| s.slot_of(id::GOLD).is_some_and(|k| s.count(Loc::Supply, k) > 0);
        // With nothing else in the step a Gold is the Doubloons' alone.
        if !others && doubloons > 0 && c != Choice::Card(id::GOLD) && golds > self.golds {
            return Some(format!("{golds} Golds gained, {} due from Doubloons", self.golds));
        }
        self.golds = self.golds.saturating_sub(golds);
        self.golds = if supply(s) { self.golds } else { 0 };
        (resolved(s) && self.golds > 0)
            .then(|| format!("{} Doubloons gained brought no Gold", std::mem::take(&mut self.golds)))
    }

    /// Each play asks what its card says, once; what is picked to be played is played.
    fn asked(&mut self, step: &Step, answered: [i32; ASKS.len()]) -> Option<String> {
        let Step { before, s, d, c, log, started, .. } = *step;
        // Under a Way or an Enchantress a Spell Scroll may do something else.
        let own = !before.has_way() && !asks_way(before, before.turn.player);
        let (mut entered, mut trashed) = (0, 0);
        for e in log {
            match e {
                Entry::Played { card, how, .. } => {
                    self.counts.plays += u64::from(place(*card).is_some());
                    entered += i32::from((*card, *how) == (id::SPELL_SCROLL, Play::Entered));
                    if let Some(i) = ASKS.iter().position(|a| a.0 == *card && *card != id::SPELL_SCROLL) {
                        self.open[i] += 1;
                    }
                }
                Entry::Moved { verb: Verb::TrashThis, cards, .. } => {
                    trashed += count_of(cards, id::SPELL_SCROLL) as i32
                }
                _ => {}
            }
        }
        if own && entered != trashed || trashed > entered && own {
            return Some(format!("{entered} Spell Scrolls played from hand and {trashed} trashed themselves"));
        }
        self.open[ASKS.len() - 1] += trashed;
        if let (Asker::Card(by), Choice::Card(card)) = (d.kind.asker, c) {
            let first = log.iter().find_map(|e| match e {
                Entry::Played { card, .. } => Some(*card),
                _ => None,
            });
            if PLAYS.contains(&(by, d.kind.step)) && first != Some(card) {
                return Some(format!("{} played {first:?} and not the {} picked", by.name(), card.name()));
            }
            let does = match (by, d.kind.step) {
                (id::HAMMER, 0) | (id::SPELL_SCROLL, 1) => Some(Verb::Gain),
                (id::PRIZE_GOAT, 0) => Some(Verb::Trash),
                _ => None,
            };
            let did = |v: Verb| {
                log.iter().any(|e| matches!(e, Entry::Moved { verb, cards, .. } if *verb == v && cards.contains(&card)))
            };
            if does.is_some_and(|v| !did(v)) {
                return Some(format!("{} picked a {} and nothing came of it", by.name(), card.name()));
            }
        }
        let still = started.is_empty()
            && !log.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::Draw | Verb::Cleanup, .. }));
        for (i, &(card, _)) in ASKS.iter().enumerate() {
            self.open[i] -= answered[i];
            if self.open[i] < 0 {
                self.open[i] = 0;
                return Some(format!("{} asked more often than it was played", card.name()));
            }
            if !resolved(s) || std::mem::take(&mut self.open[i]) == 0 {
                continue;
            }
            let hand = Loc::Hand(before.turn.player);
            let could = match card {
                id::PRIZE_GOAT => still && any(s, hand, |_| true),
                id::STAFF => still && any(s, hand, |k| s.types_of(k).has(Types::ACTION)),
                id::HAMMER | id::SPELL_SCROLL => {
                    let cheap = |s: &State| {
                        any(s, Loc::Supply, |k| s.in_supply(k) && coins(s, s.id(k)).is_some_and(|n| n <= 4))
                    };
                    cheap(before) && cheap(s)
                }
                _ => true,
            };
            if could {
                return Some(format!("{} was played and did not ask", card.name()));
            }
        }
        None
    }

    /// The coins and Buys of the step, where Loots and plain Treasures alone give them.
    fn paid(&mut self, &Step { before, s, d, c, log, .. }: &Step) -> Option<String> {
        let p = before.turn.player;
        let judged = match d.kind.asker {
            Asker::Turn(Phase::Treasure) => d.kind.step == 0,
            Asker::Card(id::KINGS_CACHE | id::AMPHORA | id::ORB) => d.kind.step == 0,
            _ => false,
        };
        // An Attack's instructions wait while the other player may still react to the play.
        let waited = std::mem::take(&mut self.unpaid);
        let judged = judged || waited != (0, 0);
        if !judged || c.is_token_move(d.kind) || !turn_goes_on(before, s) || before.has_minus_coin(p) {
            return None;
        }
        let mut due = match (d.kind.asker, c) {
            (Asker::Card(id::AMPHORA), Choice::Mode(0)) | (Asker::Card(id::ORB), Choice::Mode(1)) => (3, 1),
            _ => waited,
        };
        let (mut loots, mut last) = (u64::from(due.0 > 0), waited);
        for e in log {
            match e {
                Entry::Played { card, .. } => {
                    let &(_, n, buys) = GIVES.iter().find(|g| g.0 == *card)?;
                    due = (due.0 + n, due.1 + buys);
                    last = (n, buys);
                    loots += u64::from(place(*card).is_some());
                }
                Entry::Moved { verb: Verb::Look | Verb::LookDiscard | Verb::Shuffle | Verb::TrashThis, .. } => {}
                Entry::Moved { verb: Verb::Reveal, .. } if waited != (0, 0) => {}
                _ => return None,
            }
        }
        let reacting = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Window(w)) if w.when == When::AttackPlayed);
        if s.stack.as_slice().iter().any(reacting) {
            self.unpaid = last;
            due = (due.0 - last.0, due.1 - last.1);
        }
        // Another copy of the pile's Trait plays twice what it says.
        if loots == 0 || super::reckless_pile(s).is_some() {
            return None;
        }
        self.counts.paid += 1;
        let gave = (s.turn.coins - before.turn.coins, s.turn.buys - before.turn.buys);
        (gave != due).then(|| format!("the Treasures played gave {gave:?} coins and Buys, {due:?} due"))
    }

    /// A Sextant looks at five cards, or all there are.
    fn sextant(&mut self, &Step { before, log, own, .. }: &Step) -> Option<String> {
        let p = before.turn.player;
        let plays = log.iter().filter(|e| matches!(e, Entry::Played { card: id::SEXTANT, .. })).count();
        if plays == 0
            || log.iter().any(|e| matches!(e, Entry::Played { card, .. } if GIVES.iter().all(|g| g.0 != *card)))
        {
            return None;
        }
        let looks: Vec<u16> = log[..own]
            .iter()
            .filter_map(|e| match e {
                Entry::Moved { player, verb: Verb::Look, count, .. } if *player == p => Some(*count),
                _ => None,
            })
            .collect();
        let due = (before.size(Loc::Deck(p)) + before.size(Loc::Discard(p))).min(5);
        let wrong = if due == 0 { !looks.is_empty() } else { looks.len() != plays || looks.iter().any(|&n| n != due) };
        wrong.then(|| format!("{plays} Sextants looked at {looks:?} cards, {due} each due"))
    }

    /// A Sword's attack reaches the other player once a play, unless something wards it off, and
    /// leaves four cards in hand. A Shield in hand is offered for each Attack and keeps it off.
    fn attacks(&mut self, step: &Step) -> Option<String> {
        let Step { before, s, d, log, started, hits, .. } = *step;
        let victim = before.turn.player.other();
        let was = self.warded;
        for e in log {
            if let Entry::Played { player, card, .. } = e {
                self.warded = None;
                self.swords += i32::from(*card == id::SWORD && !shielded(before, player.other()));
            }
        }
        let last = log.iter().rposition(|e| matches!(e, Entry::Played { .. }));
        if let (Some(i), true) = (last, started.is_empty()) {
            if let Entry::Played { player, card, how } = &log[i] {
                let attack = info(*card).types.has(Types::ATTACK);
                let q = player.other();
                let held = s.slot_of(id::SHIELD).is_some_and(|k| s.count(Loc::Hand(q), k) > 0);
                let asks = s.decision().is_some_and(|d| {
                    d.subject == q
                        && matches!(d.kind.asker, Asker::Turn(_))
                        && d.kind.step == 1
                        && s.legal().contains(Choice::Card(id::SHIELD))
                });
                let called = d.kind.step == 1 && matches!(d.kind.asker, Asker::Turn(_));
                if attack && held && !shielded(before, q) && !called && *how != Play::Supply && !asks {
                    return Some(format!("{q:?} holds a Shield and is not offered it for the {}", card.name()));
                }
            }
        }
        let warded = if last.is_some() { None } else { was };
        for &(card, p, _) in hits {
            if warded == Some(p) {
                return Some(format!("{} reached {p:?} behind a Shield", card.name()));
            }
            if card == id::SWORD {
                self.swords -= 1;
                if self.swords < 0 {
                    self.swords = 0;
                    return Some("a Sword reached the other player twice".to_string());
                }
                let quiet = started.is_empty() && d.kind.asker != Asker::Card(id::SWORD);
                self.cut = self.cut.or(quiet.then_some((p, before.size(Loc::Hand(p)), 0)));
            }
        }
        if let Some((p, found, gone)) = self.cut {
            let mut gone = gone;
            for e in log {
                let Entry::Moved { player, verb, count, .. } = e else { continue };
                if *player != p {
                    continue;
                }
                match verb {
                    Verb::Discard | Verb::DiscardTogether => gone += count,
                    Verb::Shuffle | Verb::Look | Verb::LookDiscard => {}
                    // Something else moves that player's cards: not the Sword's to answer for.
                    _ => {
                        self.cut = None;
                        return self.over(s);
                    }
                }
            }
            self.cut = Some((p, found, gone));
            if resolved(s) {
                self.cut = None;
                let due = found.saturating_sub(4);
                if started.is_empty() && gone != due {
                    return Some(format!("a Sword discarded {gone} cards of {victim:?}'s {found}, {due} due"));
                }
            }
        }
        self.over(s)
    }

    /// No Sword is left whose attack did nothing.
    fn over(&mut self, s: &State) -> Option<String> {
        if !resolved(s) {
            return None;
        }
        self.warded = None;
        (std::mem::take(&mut self.swords) > 0).then(|| "a Sword reached nobody and nothing warded it off".to_string())
    }
}

/// How a game with Loots starts: two of each of the fifteen, face down, beside the Supply; a game
/// without a card that gains one has none.
pub(super) fn start_differs(s: &State) -> Option<String> {
    let gives = s.slot_of(id::JEWELLED_EGG).is_some() || has_landscape(s, id::LOOTING);
    let there = LOOTS.iter().filter(|&&c| s.slot_of(c).is_some()).count();
    if there != if gives { LOOTS.len() } else { 0 } {
        return Some(format!("{there} kinds of Loot in the game, a card that gains one: {gives}"));
    }
    if let Some(c) = LOOTS.iter().find(|&&c| s.slot_of(c).is_some_and(|k| s.in_supply(k))) {
        return Some(format!("{} is in the Supply", c.name()));
    }
    None
}

#[cfg(test)]
#[path = "loots/tests.rs"]
mod tests;
