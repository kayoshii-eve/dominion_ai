//! The self-check's record of the landscapes with an owner: who has a cube on which Project, who
//! holds the Flag, and what each does for its owner and nobody else. Read from the public log and
//! the choices, never from the engine's windows, its marks or the cards' own frames.
//!
//! - A Project is bought once by each player, two in all, and its cube lies where the log says.
//! - Each player who gains or trashes a Flag Bearer takes up its trigger, the Flag stays with whoever
//!   took it up last (Q-0431), and its holder's next hand is one card larger.
//! - A turn that starts with nothing else to act starts with one Action, one Buy, and what the
//!   Projects of its player add.
//! - Sewers may trash one card for each card its owner trashes otherwise, is asked each time the
//!   hand holds a card, and trashes one card each time it is taken up.

use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, info, Artifact, CardId, Player, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Verb};
use crate::zones::Loc;

use super::tokens::{hand_sizes, Lies};
use super::TurnKind;

/// Cubes a player has for the whole game (`docs/rules/cards/renaissance.md`).
const CUBES: usize = 2;

/// Games with a Project or a Flag Bearer, and what was seen in them. Printed only when a game had
/// one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Owned {
    pub games: u64,
    /// Projects bought, and how many of them by a player who had one already.
    pub bought: u64,
    pub second: u64,
    /// Times the Flag changed hands, and from the other player.
    pub flags: u64,
    pub captured: u64,
    /// Next hands compared while the Flag was held by the player who drew them.
    pub hands: u64,
    /// Starts of turn compared with a Barracks or a Fair of the turn's player.
    pub starts: u64,
    /// Cards an owner of Sewers trashed otherwise, and with it.
    pub heard: u64,
    pub sewers: u64,
}

impl Owned {
    pub(super) fn absorb(&mut self, later: &Owned) {
        let Owned { games, bought, second, flags, captured, hands, starts, heard, sewers } = *later;
        self.games += games;
        self.bought += bought;
        self.second += second;
        self.flags += flags;
        self.captured += captured;
        self.hands += hands;
        self.starts += starts;
        self.heard += heard;
        self.sewers += sewers;
    }
}

/// A step as the record receives it.
pub(super) struct Step<'a> {
    pub(super) before: &'a State,
    pub(super) s: &'a State,
    pub(super) d: Decision,
    pub(super) c: Choice,
    /// P0's log of the step, in order, and how many of its entries came before the turn that began
    /// in the step, if one did.
    pub(super) log: &'a [Entry],
    pub(super) own: usize,
    /// The -1 Card token at the last Clean-up, and the cards other effects drew after that hand.
    pub(super) token: Lies,
    pub(super) gifts: u16,
}

#[derive(Clone, Debug, Default)]
pub(super) struct OwnedRecord {
    pub(super) counts: Owned,
    cubes: [Vec<CardId>; Player::COUNT],
    flag: Option<Player>,
    /// Who gained or trashed a Flag Bearer since the last main decision, and who took up its
    /// trigger, in the order the triggers resolved.
    movers: Vec<Player>,
    takers: Vec<Player>,
    /// Cards each player trashed while owning Sewers, less the ones Sewers trashed; the times it was
    /// taken up in a window; and the cards it was asked for.
    heard: [u64; Player::COUNT],
    taken: [u64; Player::COUNT],
    asked: [u64; Player::COUNT],
    /// Of the step in hand: the cards Sewers was asked for.
    now: [u64; Player::COUNT],
    /// Of the step in hand: the answers given to cards, the run loop's too.
    answers: u32,
    /// A turn has begun with nothing in play, and nothing has happened in it but its first window.
    fresh: bool,
}

fn trashed(e: &Entry) -> Option<(Player, u16, &[CardId])> {
    match e {
        Entry::Moved {
            player,
            verb: Verb::Trash | Verb::TrashFromDeck | Verb::TrashTogether | Verb::TrashThis,
            count,
            cards,
            ..
        } => Some((*player, *count, cards)),
        _ => None,
    }
}

fn moves_of(e: &Entry, p: Player) -> bool {
    matches!(e, Entry::Moved { player, .. } if *player == p)
}

/// Whether the engine asks nobody, or a player what to do next in a phase: no window is open.
fn main_decision(s: &State) -> bool {
    s.decision().is_none_or(|d| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 0)))
}

fn offers_sewers(s: &State, p: Player) -> bool {
    let window = |d: Decision| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 1)) && d.subject == p;
    s.decision().is_some_and(window) && s.legal().contains(Choice::Card(id::SEWERS))
}

impl OwnedRecord {
    pub(super) fn of(s: &State) -> Option<OwnedRecord> {
        let projects = s.landscapes.ids.as_slice().iter().any(|&c| info(c).types.has(Types::PROJECT));
        (projects || s.slot_of(id::FLAG_BEARER).is_some()).then(|| OwnedRecord {
            counts: Owned { games: 1, ..Owned::default() },
            cubes: [Player::P0, Player::P1].map(|p| Self::cubes(s, p)),
            flag: s.holder(Artifact::Flag),
            ..OwnedRecord::default()
        })
    }

    /// The Projects the state says `p` has a cube on.
    fn cubes(s: &State, p: Player) -> Vec<CardId> {
        let mut all: Vec<CardId> = s.observe(p.other()).projects(p).collect();
        all.sort();
        all
    }

    /// One answer, the agent's or the run loop's.
    pub(super) fn see(&mut self, d: Decision, c: Choice) {
        let p = d.subject.index();
        self.answers += u32::from(matches!(d.kind.asker, Asker::Card(_)));
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 1, Choice::Card(id::SEWERS)) => self.taken[p] += 1,
            (Asker::Turn(_), 1, Choice::Card(id::FLAG_BEARER)) => self.takers.push(d.subject),
            (Asker::Card(id::SEWERS), _, Choice::Card(_)) => {
                self.asked[p] += 1;
                self.now[p] += 1;
            }
            _ => {}
        }
    }

    /// The first difference after a step.
    pub(super) fn differs(&mut self, step: &Step<'_>) -> Option<String> {
        let wrong = self.read(step);
        let wrong = wrong.or_else(|| self.sewers_differ(step));
        let wrong = wrong.or_else(|| self.owners_differ(step.s));
        let wrong = wrong.or_else(|| self.start_differs(step));
        (self.now, self.answers) = ([0; Player::COUNT], 0);
        wrong
    }

    fn read(&mut self, step: &Step<'_>) -> Option<String> {
        let mut wrong = None;
        for (i, e) in step.log.iter().enumerate() {
            if i == step.own {
                // The hand for the next turn has been drawn: `hand_differs` needs the holder then.
                wrong = wrong.or_else(|| self.hand_differs(step));
            }
            match e {
                &Entry::Bought { player, event } if info(event).types.has(Types::PROJECT) => {
                    let cubes = &mut self.cubes[player.index()];
                    self.counts.bought += 1;
                    self.counts.second += u64::from(!cubes.is_empty());
                    if cubes.contains(&event) || cubes.len() == CUBES {
                        wrong = wrong.or(Some(format!("{player:?} bought {} with {cubes:?}", event.name())));
                    }
                    cubes.push(event);
                    cubes.sort();
                }
                &Entry::Took { player, artifact: Artifact::Flag } => {
                    if !self.movers.contains(&player) || self.flag == Some(player) {
                        wrong = wrong.or(Some(format!("{player:?} took the Flag for no Flag Bearer")));
                    }
                    self.counts.flags += 1;
                    self.counts.captured += u64::from(self.flag.is_some());
                    self.flag = Some(player);
                }
                Entry::Moved { player, verb: Verb::Gain, cards, .. } if cards.contains(&id::FLAG_BEARER) => {
                    self.movers.push(*player);
                }
                _ => {}
            }
            if let Some((p, n, cards)) = trashed(e) {
                if cards.contains(&id::FLAG_BEARER) {
                    self.movers.push(p);
                }
                if self.cubes[p.index()].contains(&id::SEWERS) {
                    self.heard[p.index()] += u64::from(n);
                    self.counts.heard += u64::from(n);
                }
            }
        }
        if step.own == step.log.len() {
            wrong = wrong.or_else(|| self.hand_differs(step));
        }
        wrong
    }

    fn owners_differ(&mut self, s: &State) -> Option<String> {
        for p in [Player::P0, Player::P1] {
            let (has, due) = (Self::cubes(s, p), &self.cubes[p.index()]);
            if has != *due {
                return Some(format!("{p:?} has cubes on {has:?}, and bought {due:?}"));
            }
        }
        if s.holder(Artifact::Flag) != self.flag {
            return Some(format!("{:?} holds the Flag, {:?} took it last", s.holder(Artifact::Flag), self.flag));
        }
        if !main_decision(s) {
            return None;
        }
        let (movers, takers) = (std::mem::take(&mut self.movers), std::mem::take(&mut self.takers));
        if movers.is_empty() && takers.is_empty() {
            return None;
        }
        let each = movers.iter().all(|m| takers.contains(m)) && takers.iter().all(|t| movers.contains(t));
        let last = takers.last().is_some_and(|&t| self.flag == Some(t));
        (!each || !last).then(|| {
            format!(
                "{:?} holds the Flag: Flag Bearers gained or trashed by {movers:?}, taken up by {takers:?}",
                self.flag
            )
        })
    }

    fn sewers_differ(&mut self, step: &Step<'_>) -> Option<String> {
        let Step { s, d, c, log, .. } = *step;
        for p in [Player::P0, Player::P1] {
            let i = p.index();
            let Some(heard) = self.heard[i].checked_sub(self.now[i]) else {
                return Some(format!("Sewers was to trash a card of {p:?}, and none was trashed"));
            };
            self.heard[i] = heard;
            self.counts.heard -= self.now[i];
            self.counts.sewers += self.now[i];
            if self.taken[i] > heard {
                let taken = self.taken[i];
                return Some(format!("{p:?} took up Sewers {taken} times for {heard} cards trashed otherwise"));
            }
            if main_decision(s) && self.taken[i] != self.asked[i] {
                return Some(format!("{p:?} took up Sewers {} times for {} cards", self.taken[i], self.asked[i]));
            }
            // A card trashed otherwise as the last thing that befell p's cards, with a card in hand.
            let last = log.iter().rposition(|e| moves_of(e, p)).filter(|&n| trashed(&log[n]).is_some());
            let hears = self.cubes[i].contains(&id::SEWERS) && self.now[i] == 0 && s.size(Loc::Hand(p)) > 0;
            if last.is_some() && hears && !offers_sewers(s, p) && !elsewhere(s, p) {
                return Some(format!("{p:?} trashed a card and was not offered Sewers: {log:?}"));
            }
        }
        if let (Asker::Card(id::SEWERS), Choice::Card(card)) = (d.kind.asker, c) {
            let first = log.first().and_then(trashed);
            // Another trash right after it answers something else, a question with one answer, or
            // is a Treasure Map's copy, which leaves the hand without a question.
            let again = self.answers == 1
                && log.get(1).is_some_and(|e| {
                    matches!(e, Entry::Moved { player, verb: Verb::Trash, cards, .. }
                        if *player == d.subject && cards.first() != Some(&id::TREASURE_MAP))
                });
            if first != Some((d.subject, 1, &[card][..])) || again {
                return Some(format!("Sewers was to trash one {}: {log:?}", card.name()));
            }
        }
        None
    }

    /// The hand drawn in the Clean-up of the step, by the player who holds the Flag then.
    fn hand_differs(&mut self, step: &Step<'_>) -> Option<String> {
        let Step { before, s, log, own, token, gifts, .. } = *step;
        let p = before.turn.player;
        let (over, next) = (s.result.is_some(), s.turn.number.wrapping_sub(before.turn.number));
        if over || next != 1 || log[own..].iter().any(|e| moves_of(e, p)) {
            return None;
        }
        let flag = u16::from(self.flag == Some(p));
        let hand = s.size(Loc::Hand(p));
        let all = hand + s.size(Loc::Deck(p)) + s.size(Loc::Discard(p));
        let full = hand_sizes(before, token, gifts + flag);
        // A possessed player's trashed cards reach the discard pile after the draws.
        let short = before.turn.kind == TurnKind::Possessed && hand < full[0];
        self.counts.hands += u64::from(flag);
        let drawn = short || full.iter().any(|&n| hand == n.min(all));
        (!drawn).then(|| format!("{hand} cards in {p:?}'s next hand, {full:?} due with {flag} Flag"))
    }

    /// The Actions and Buys of a turn in which nothing but its player's Projects can have given any.
    fn start_differs(&mut self, step: &Step<'_>) -> Option<String> {
        let Step { before, s, d, c, log, own, .. } = *step;
        let p = s.turn.player;
        if s.turn.number != before.turn.number {
            self.fresh = log[own..].is_empty() && s.size(Loc::InPlay(p)) == 0;
        } else if !log.is_empty() || c.is_token_move(d.kind) {
            self.fresh = false;
        }
        let asker = s.decision()?.kind.asker;
        let waits = |by| {
            let of_start = [id::LOST_IN_THE_WOODS, id::CAVE_DWELLERS, id::KIND_EMPEROR].map(Asker::Card);
            by == Asker::Turn(Phase::Start) || of_start.contains(&by)
        };
        // Lost in the Woods, Cave Dwellers and Kind Emperor ask while the other starts may still wait.
        if !self.fresh || waits(asker) {
            return None;
        }
        self.fresh = false;
        let one = |c: CardId| u8::from(self.cubes[p.index()].contains(&c));
        let due = (1 + one(id::BARRACKS), 1 + one(id::FAIR));
        self.counts.starts += u64::from(due != (1, 1));
        let has = (s.turn.actions, s.turn.buys);
        (has != due).then(|| format!("{p:?}'s turn starts with {has:?} Actions and Buys, {due:?} due"))
    }
}

/// Whether the engine asks somebody else first, or `p` in a window that is not the trash's.
fn elsewhere(s: &State, p: Player) -> bool {
    !main_decision(s) && s.decision().is_some_and(|d| d.subject != p)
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

    /// What a test changes after the last choice: the state, or the log the record is shown.
    type Spoil = fn(&mut Game, &mut Vec<Entry>);
    const NOTHING: Spoil = |_, _| {};

    /// What the record says of the choices `picks` from `g`, when `spoil` changes what the last of
    /// them leaves. `first` changes the game the engine plays, and not the record.
    fn says_from(mut g: Game, first: fn(&mut Game), picks: &[Choice], spoil: Spoil) -> String {
        let mut r = OwnedRecord::of(&g.s).expect("a game it watches");
        first(&mut g);
        for (i, &c) in picks.iter().enumerate() {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            r.see(d, c);
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            let mut steps = Steps::measuring();
            g.s.step_with(c, &mut watched, &mut steps).expect("legal");
            g.rng = watched.inner;
            steps.take_auto().iter().for_each(|a| r.see(a.decision, a.choice));
            let mut log = watched.journal.in_order_seen_by(P0);
            let began = g.s.turn.number != before.turn.number;
            let next = if began { watched.journal.latest_turn_seen_by(P0).len() } else { 0 };
            let own = log.len() - next;
            if i + 1 == picks.len() {
                spoil(&mut g, &mut log);
            }
            let own = own.min(log.len());
            let step = Step { before: &before, s: &g.s, d, c, log: &log, own, token: Lies::No, gifts: 0 };
            if let Some(wrong) = r.differs(&step) {
                return wrong;
            }
        }
        String::new()
    }

    fn says(g: Game, picks: &[Choice], spoil: Spoil) -> String {
        says_from(g, |_| {}, picks, spoil)
    }

    /// `picks` are right by the record, and wrong with each of `spoils`, for the reason it names.
    fn finds(name: &str, g: Game, picks: &[Choice], spoils: &[(&str, Spoil)]) {
        assert_eq!(says(g, picks, NOTHING), "", "{name}");
        for (i, &(why, spoil)) in spoils.iter().enumerate() {
            let said = says(g, picks, spoil);
            assert!(said.contains(why), "{name}, wrong {i}: {said:?} without {why:?}");
        }
    }

    fn projects(piles: &[&str], landscapes: &[&str]) -> Game {
        Game::of(Kingdom::from_names(piles, landscapes).expect("cards the loop runs"), Rules::default(), 41)
    }

    /// A cube not put down, put down twice, or for the other player; the Flag not taken, given to
    /// the other player, or taken twice.
    #[test]
    fn the_owned_record_reports_a_wrong_owner() {
        let mut g = projects(&["Flag Bearer"], &["Barracks", "Fair"]);
        g.buy_phase(P0, &[id::GOLD; 4]);
        g.set_buys(3);
        finds(
            "a Project bought",
            g,
            &[card(id::BARRACKS)],
            &[
                ("cubes", |g, _| g.s.tokens[0].projects = 0),
                ("cubes", |g, _| g.own(P0, id::FAIR)),
                ("cubes", |g, _| g.own(P1, id::BARRACKS)),
                ("bought Barracks with", |_, log| log.push(log[0].clone())),
            ],
        );
        finds(
            "a Flag Bearer gained",
            g,
            &[card(id::FLAG_BEARER)],
            &[
                ("holds the Flag", |g, _| g.s.landscapes.artifacts = Default::default()),
                ("holds the Flag", |g, _| g.give(P1, Artifact::Flag)),
                ("holds the Flag", |g, log| {
                    g.s.landscapes.artifacts = Default::default();
                    log.retain(|e| !matches!(e, Entry::Took { .. }));
                }),
                ("took the Flag for no", |_, log| {
                    let took = log.iter().find(|e| matches!(e, Entry::Took { .. })).expect("it was taken").clone();
                    log.push(took);
                }),
            ],
        );
    }

    /// The Flag's card not drawn, drawn twice, or drawn for a player who does not hold it.
    #[test]
    fn the_owned_record_reports_a_next_hand_of_the_wrong_size() {
        let mut g = Game::new(&["Flag Bearer"]);
        g.arrange(P0, &[id::SILVER, id::SILVER], &[id::COPPER; 12], &[], &[]);
        g.set_buys(1);
        g.until(P0, Phase::Treasure);
        let picks = [Choice::Mode(0), card(id::FLAG_BEARER)];
        finds(
            "the hand after",
            g,
            &picks,
            &[("next hand", |g, _| {
                g.to_hand(P0, id::COPPER);
            })],
        );
        g.buy_phase(P0, &[id::SILVER, id::SILVER]);
        let none = says(g, &[Choice::Stop], NOTHING);
        assert_eq!(none, "", "five cards without the Flag");
        g.give(P0, Artifact::Flag);
        assert_eq!(says(g, &[Choice::Stop], NOTHING), "", "six with it");
        // The Clean-up draws five, and the record knows of a Flag.
        let flagless = |g: &mut Game| g.s.landscapes.artifacts = Default::default();
        let back: Spoil = |g, _| g.give(P0, Artifact::Flag);
        assert!(says_from(g, flagless, &[Choice::Stop], back).contains("5 cards in Player(0)'s next hand"));
    }

    /// A Project that does not act at the start of its owner's turn, acts twice, or acts for the
    /// other player.
    #[test]
    fn the_owned_record_reports_a_start_of_turn_that_is_not_its_projects() {
        let mut g = projects(&["Village"], &["Barracks", "Fair"]);
        g.own(P1, id::BARRACKS);
        g.buy_phase(P0, &[id::COPPER]);
        let spoils: [(&str, Spoil); 3] = [
            ("starts with", |g, _| g.s.turn.actions -= 1),
            ("starts with", |g, _| g.s.turn.actions += 1),
            ("starts with", |g, _| g.s.turn.buys += 1),
        ];
        finds("Barracks", g, &[Choice::Stop], &spoils);
        g.own(P1, id::FAIR);
        finds("both", g, &[Choice::Stop, card(id::FAIR)], &spoils);
    }

    /// Both players gain a Flag Bearer one after the other within one effect: the Flag ends with
    /// the second (Q-0431), and the record reports it left with the first.
    #[test]
    fn the_owned_record_reports_the_flag_left_with_an_earlier_taker() {
        let mut g = Game::new(&["Flag Bearer"]);
        g.buy_phase(P0, &[id::COPPER]);
        let d = g.s.decision().expect("the Buy decision");
        let said = |spoil: Spoil| {
            let mut r = OwnedRecord::of(&g.s).expect("watched");
            let mut at = g;
            let mut watched = Watched { inner: at.rng, journal: Journal::default() };
            let mut steps = at.gain_in_turn(id::FLAG_BEARER, &[P0, P1], &mut watched);
            steps.take_auto().iter().for_each(|a| r.see(a.decision, a.choice));
            let mut log = watched.journal.in_order_seen_by(P0);
            spoil(&mut at, &mut log);
            let own = log.len();
            let step = Step { before: &g.s, s: &at.s, d, c: Choice::Stop, log: &log, own, token: Lies::No, gifts: 0 };
            r.differs(&step).unwrap_or_default()
        };
        assert_eq!(said(NOTHING), "");
        let kept: Spoil = |g, log| {
            g.give(P0, Artifact::Flag);
            let second = log.iter().rposition(|e| matches!(e, Entry::Took { .. })).expect("taken twice");
            log.remove(second);
        };
        assert!(said(kept).contains("holds the Flag"), "{}", said(kept));
    }

    /// Sewers not offered to its owner or offered twice for one card, and a trash by it that did not
    /// happen, was of another card, or happened twice.
    #[test]
    fn the_owned_record_reports_a_sewers_not_heard_or_heard_twice() {
        let mut g = projects(&["Moneylender"], &["Sewers"]);
        g.own(P0, id::SEWERS);
        let hand = [id::MONEYLENDER, id::COPPER, id::ESTATE, id::SILVER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let picks = [card(id::MONEYLENDER), card(id::COPPER), card(id::SEWERS), card(id::ESTATE)];
        finds(
            "one card more",
            g,
            &picks,
            &[
                ("took up Sewers", |_, log| log.retain(|e| trashed(e).is_none())),
                ("was to trash one Estate", |_, log| log.insert(0, log[0].clone())),
                ("was to trash one Estate", |_, log| {
                    if let Entry::Moved { cards, .. } = &mut log[0] {
                        *cards = vec![id::SILVER];
                    }
                }),
            ],
        );
        assert_eq!(says(g, &[picks[0], picks[1], Choice::Stop], NOTHING), "", "declined");

        // The engine without the cube the record knows of: the window stays shut.
        let deaf = |g: &mut Game| g.s.tokens[0].projects = 0;
        let mut played = g;
        played.play(id::MONEYLENDER);
        assert!(says_from(played, deaf, &picks[1..2], NOTHING).contains("not offered"));

        // A window that opens for the card Sewers trashed.
        let mut r = OwnedRecord::of(&g.s).expect("watched");
        let mut at = g;
        at.play(id::MONEYLENDER);
        at.step(card(id::COPPER));
        let d = at.s.decision().expect("the window");
        r.heard[0] = 1;
        r.see(d, card(id::SEWERS));
        r.see(d, card(id::SEWERS));
        let none = Step { before: &at.s, s: &at.s, d, c: Choice::Stop, log: &[], own: 0, token: Lies::No, gifts: 0 };
        assert!(r.differs(&none).is_some_and(|e| e.contains("took up Sewers 2 times")));
    }
}
