//! Recording and replay.
//!
//! A game is its kingdom, its rules, its choices, and its chance outcomes, in the order they
//! happened. Forced decisions are not logged: the engine answers them itself, and `Rules` (part
//! of the log) says when. With every chance outcome recorded, replay needs no seed.
//!
//! A log may leave an outcome out: a `Drew` or `Top` event without its card says that the engine
//! picked a card there, not which (the other player's ordinary draws in a site log, the user's
//! answer of 2026-12-16, Q-0003). The script answers such an event with its fallback generator.
//! The fallback is stepped at every chance outcome, logged or not, so a log recorded from a
//! generator with seed `s` replays exactly when `fallback_seed` is `s`, whatever it leaves out.
//!
//! A log is the full record of a game, never what a player knows. Whole, or with the cards of
//! its draws left out, it holds every choice of both players: the answers a player gives in
//! private (a reaction declined, a card kept at a question about it, the cards discarded beyond
//! the top, a card put on the deck from the hand or the discard pile) and the choices at
//! decisions that pass without a public act. It is for replay and for a developer reading a game.
//! Give a player or an agent an `Observation` as what that player knows, and a `PlayerLog`
//! (`GameLog::seen_by`, `view.rs`) as the log that player may see, never the `GameLog` itself.

use crate::chance::{Chance, DrawEvent, DrawKind, DrawPick, FateDeck, Rng};
use crate::decision::{Choice, Illegal};
use crate::ids::{CardId, Player};
use crate::setup::{Kingdom, SetupError};
use crate::state::{Rules, State};
use crate::view::{shows_choice, Entry, Journal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A choice of `actor`, whoever may see it at a table: a private answer is a `Choice` too.
    Choice {
        actor: Player,
        choice: Choice,
    },
    /// A card out of `player`'s deck (`DrawKind::Deck`). `None`: the log does not show which.
    Drew {
        player: Player,
        card: Option<CardId>,
    },
    /// The card shown on top of `player`'s discard pile (`DrawKind::Top`). `None`: the log does
    /// not show which.
    Top {
        player: Player,
        card: Option<CardId>,
    },
    /// The next card of a shuffled Supply pile (`DrawKind::Pile`).
    TurnedUp {
        card: CardId,
    },
    Fate {
        deck: FateDeck,
        index: u8,
    },
}

/// The full record of one game: the kingdom, the rules, and every event in order.
///
/// This is not a view of any player. It holds the choices of both players, including private
/// answers and choices at decisions that pass without a public act, and with the cards of the
/// draws left out (`card: None`) it still holds them. Two games that one player cannot tell apart
/// from what that player has seen have different logs (a declined reaction, a card kept at
/// Library's question, discards beyond the top, a card put on the deck). Use it to replay a game
/// and to read one as a developer. Never hand it to a player or to an agent as what that player
/// knows: that is an `Observation`, and the log a player may see is a `PlayerLog` (`seen_by`).
#[derive(Clone, Debug)]
pub struct GameLog {
    pub kingdom: Kingdom,
    /// Part of the game: replay must take single-choice decisions the same way (G7).
    pub rules: Rules,
    /// Seeds the generator that answers the outcomes the log leaves out (G5).
    pub fallback_seed: u64,
    pub events: Vec<Event>,
}

/// Wraps a `Chance` and appends each outcome to a log. The caller appends the choices. What it
/// builds is the full record of the game (`GameLog`), not a view of any player.
pub struct Recorder<'a> {
    pub inner: &'a mut dyn Chance,
    pub events: &'a mut Vec<Event>,
}

impl Chance for Recorder<'_> {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        let pick = self.inner.card(ev);
        // The kind the engine takes: a pick the set lacks takes its lowest kind (`DrawPick`).
        let taken = if ev.pool.get(pick.0) > 0 { pick.0 } else { ev.pool.iter().next().map_or(pick.0, |(k, _)| k) };
        let (player, card) = (ev.player, ev.kinds.id_of(taken));
        self.events.push(match ev.kind {
            DrawKind::Deck => Event::Drew { player, card: Some(card) },
            DrawKind::Top => Event::Top { player, card: Some(card) },
            DrawKind::Pile => Event::TurnedUp { card },
        });
        pick
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        let index = self.inner.fate(deck, remaining);
        self.events.push(Event::Fate { deck, index });
        index
    }
}

/// Answers chance from a log, in order, and records the first event that does not fit. A
/// human log's lines become events through a parser outside the engine (a developer tool).
pub struct Script<'a> {
    events: &'a [Event],
    at: usize,
    mismatch: Option<Mismatch>,
    /// Answers the outcomes the log leaves out. Stepped at every outcome (module documentation).
    fallback: Rng,
    /// The acts of the replayed steps, kept for a player's log (`GameLog::seen_by`).
    journal: Option<Journal>,
}

impl<'a> Script<'a> {
    pub fn new(events: &'a [Event], fallback: Rng) -> Script<'a> {
        Script { events, at: 0, mismatch: None, fallback, journal: None }
    }

    /// The position of the next event.
    pub fn at(&self) -> usize {
        self.at
    }

    /// The next event, which must be a choice of `actor`.
    pub fn next_choice(&mut self, actor: Player) -> Result<Choice, Mismatch> {
        let at = self.at;
        match self.events.get(at) {
            Some(&Event::Choice { actor: a, choice }) if a == actor => {
                self.at += 1;
                Ok(choice)
            }
            Some(_) => Err(Mismatch::Event { at }),
            None => Err(Mismatch::Length { at }),
        }
    }

    pub fn mismatch(&self) -> Option<&Mismatch> {
        self.mismatch.as_ref()
    }

    fn fail(&mut self, m: Mismatch) {
        self.mismatch.get_or_insert(m);
    }
}

/// `Chance` cannot fail, so a script that cannot answer records the mismatch, answers with its
/// fallback, and the replay loop stops at its next check.
impl Chance for Script<'_> {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        let fallback = self.fallback.card(ev);
        let at = self.at;
        let logged = match (self.events.get(at), ev.kind) {
            (Some(&Event::Drew { player, card }), DrawKind::Deck)
            | (Some(&Event::Top { player, card }), DrawKind::Top)
                if player == ev.player =>
            {
                card
            }
            (Some(&Event::TurnedUp { card }), DrawKind::Pile) => Some(card),
            (Some(_), _) => {
                self.fail(Mismatch::Event { at });
                return fallback;
            }
            (None, _) => {
                self.fail(Mismatch::Length { at });
                return fallback;
            }
        };
        self.at += 1;
        match logged.map(|c| (c, ev.find(c))) {
            None => fallback,
            Some((_, Some(pick))) => pick,
            Some((card, None)) => {
                self.fail(Mismatch::Draw { at, logged: card });
                fallback
            }
        }
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        let fallback = self.fallback.fate(deck, remaining);
        let at = self.at;
        match self.events.get(at) {
            Some(&Event::Fate { deck: d, index }) if d == deck && index < 16 && remaining >> index & 1 == 1 => {
                self.at += 1;
                if let Some(j) = &mut self.journal {
                    j.fate(deck, index);
                }
                index
            }
            Some(_) => {
                self.fail(Mismatch::Event { at });
                fallback
            }
            None => {
                self.fail(Mismatch::Length { at });
                fallback
            }
        }
    }

    fn journal(&mut self) -> Option<&mut Journal> {
        self.journal.as_mut()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mismatch {
    Setup(SetupError),
    /// The set the engine picks from lacks the log's card.
    Draw {
        at: usize,
        logged: CardId,
    },
    /// The log's event is not what the engine asks for there: a draw where a top card was asked
    /// or the other way round, another player's card, a chance outcome where the engine asks for
    /// a choice or the other way round, a choice by another actor, a Boon or Hex not left.
    Event {
        at: usize,
    },
    /// The log's choice is not legal at that point.
    Choice {
        at: usize,
        illegal: Illegal,
    },
    /// The log ended before the game, or the game before the log.
    Length {
        at: usize,
    },
}

/// Plays the log's game again and returns its final state, or the first event that does not fit.
/// The final state is the real one, which holds every player's cards: it is not for a player.
pub fn replay(log: &GameLog) -> Result<State, Mismatch> {
    run(log, None).map(|(s, _)| s)
}

/// `replay`, and with a viewer the entries of that viewer's log (`GameLog::seen_by`): its own
/// choices, and what it saw of each step's acts.
pub(crate) fn run(log: &GameLog, viewer: Option<Player>) -> Result<(State, Vec<Entry>), Mismatch> {
    let mut script = Script::new(&log.events, Rng::new(log.fallback_seed));
    script.journal = viewer.map(|_| Journal::default());
    let mut entries = Vec::new();
    let seen = |script: &mut Script, entries: &mut Vec<Entry>| {
        if let (Some(v), Some(j)) = (viewer, &mut script.journal) {
            crate::view::append(entries, j.drain_seen_by(v));
        }
    };
    let start = log.kingdom.start(log.rules, &mut script);
    if let Some(m) = script.mismatch() {
        return Err(m.clone());
    }
    let mut s = start.map_err(Mismatch::Setup)?;
    seen(&mut script, &mut entries);
    while let Some(d) = s.decision() {
        let at = script.at();
        let c = script.next_choice(d.actor)?;
        if viewer.is_some_and(|v| shows_choice(d.actor, d.kind.asker, v)) {
            entries.push(Entry::Chose(c));
        }
        s.step(c, &mut script).map_err(|illegal| Mismatch::Choice { at, illegal })?;
        if let Some(m) = script.mismatch() {
            return Err(m.clone());
        }
        seen(&mut script, &mut entries);
    }
    if script.at() < log.events.len() {
        return Err(Mismatch::Length { at: script.at() });
    }
    Ok((s, entries))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::id;
    use crate::selfcheck::{choose, random_kingdom, Agent};
    use crate::setup::Kingdom;

    /// A recorded game of the self-check's kingdoms: its log and its final state. The chance
    /// source is `Rng::new(seed)`, so `seed` as the fallback replays it exactly.
    fn recorded(seed: u64, agent: Agent) -> (GameLog, State) {
        let mut pick = Rng::new(seed ^ 0xa9e);
        let kingdom = random_kingdom(&mut pick);
        let rules = Rules { auto_single: seed % 2 == 0 };
        let mut rng = Rng::new(seed);
        let mut events = Vec::new();
        let mut s = kingdom.start(rules, &mut Recorder { inner: &mut rng, events: &mut events }).expect("setup");
        while let Some(d) = s.decision() {
            assert!(s.turn.number < 1_000, "seed {seed}: a game that does not end");
            let c = choose(agent, d, &s.legal(), &mut pick);
            events.push(Event::Choice { actor: d.actor, choice: c });
            s.step(c, &mut Recorder { inner: &mut rng, events: &mut events }).expect("legal");
        }
        (GameLog { kingdom, rules, fallback_seed: seed, events }, s)
    }

    fn with(log: &GameLog, at: usize, e: Event) -> GameLog {
        let mut events = log.events.clone();
        events[at] = e;
        GameLog { events, ..log.clone() }
    }

    fn positions(log: &GameLog, f: impl Fn(&Event) -> bool) -> Vec<usize> {
        log.events.iter().enumerate().filter(|(_, e)| f(e)).map(|(i, _)| i).collect()
    }

    #[test]
    fn a_recorded_game_replays_to_the_same_final_state() {
        for seed in 0..40 {
            let (log, end) = recorded(seed, if seed % 3 == 0 { Agent::Greedy } else { Agent::Uniform });
            assert!(log.events.iter().any(|e| matches!(e, Event::Top { .. })), "seed {seed}: tops are logged");
            assert_eq!(replay(&log), Ok(end), "seed {seed}");
            let other = GameLog { fallback_seed: seed ^ 0xffff, ..log.clone() };
            assert_eq!(replay(&other), Ok(end), "seed {seed}: a whole log needs no seed");
        }
    }

    /// Games with Outpost turns and possessed turns replay exactly from their logs, with another
    /// fallback seed: every chance outcome is logged, and each choice of a possessed turn is
    /// logged with its actor, the possessor, which replay asks for. The kingdoms hold Possession
    /// and Outpost; the greedy agent buys and plays them.
    #[test]
    fn games_with_extra_turns_and_possessed_turns_replay_without_the_seed() {
        let (mut outpost, mut possessed, mut possessor_choices) = (0, 0, 0);
        for seed in 0..60 {
            let mut pick = Rng::new(seed ^ 0x9055);
            let mut names = vec!["Possession", "Outpost"];
            let others = crate::selfcheck::BASE_SET;
            while names.len() < 10 {
                let n = others[pick.below(others.len() as u32) as usize];
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            let kingdom = Kingdom::from_names(&names, &[]).expect("runs");
            let rules = Rules { auto_single: seed % 2 == 0 };
            let mut rng = Rng::new(seed);
            let mut events = Vec::new();
            let mut s = kingdom.start(rules, &mut Recorder { inner: &mut rng, events: &mut events }).expect("setup");
            let mut kinds = Vec::new();
            while let Some(d) = s.decision() {
                assert!(s.turn.number < 1_000, "seed {seed}: a game that does not end");
                if kinds.last() != Some(&(s.turn.number, s.turn.kind)) {
                    kinds.push((s.turn.number, s.turn.kind));
                }
                possessor_choices += usize::from(d.actor != d.subject);
                let c = choose(Agent::Greedy, d, &s.legal(), &mut pick);
                events.push(Event::Choice { actor: d.actor, choice: c });
                s.step(c, &mut Recorder { inner: &mut rng, events: &mut events }).expect("legal");
            }
            outpost += kinds.iter().filter(|k| k.1 == crate::turn::TurnKind::Outpost).count();
            possessed += kinds.iter().filter(|k| k.1 == crate::turn::TurnKind::Possessed).count();
            let log = GameLog { kingdom, rules, fallback_seed: seed ^ 0xffff, events };
            assert_eq!(replay(&log), Ok(s), "seed {seed}");
        }
        println!("replayed turns: outpost={outpost} possessed={possessed} possessor_choices={possessor_choices}");
        assert!(outpost >= 20 && possessed >= 20 && possessor_choices >= 100);
    }

    /// Every third draw left without its card: the fallback, seeded as the game was and stepped
    /// at every outcome, deals the same cards again.
    #[test]
    fn a_log_with_one_draw_in_three_left_out_replays() {
        for seed in 0..40 {
            let (log, end) = recorded(seed, Agent::Uniform);
            let mut n = 0;
            let mut left_out = 0;
            let events = log
                .events
                .iter()
                .map(|&e| match e {
                    Event::Drew { player, .. } => {
                        n += 1;
                        if n % 3 == 0 {
                            left_out += 1;
                            Event::Drew { player, card: None }
                        } else {
                            e
                        }
                    }
                    other => other,
                })
                .collect();
            assert!(left_out * 3 + 2 >= n && left_out > 10, "seed {seed}: {left_out} of {n} draws left out");
            assert_eq!(replay(&GameLog { events, ..log }), Ok(end), "seed {seed}");
        }
    }

    /// A draw changed to a card the deck does not hold at that point is reported at its position:
    /// a card outside every game the engine runs, and a Silver among the first hands, which come
    /// from the starting decks of Coppers and Estates.
    #[test]
    fn a_changed_draw_is_reported_at_its_position() {
        for seed in 0..20 {
            let (log, _) = recorded(seed, Agent::Uniform);
            let draws = positions(&log, |e| matches!(e, Event::Drew { card: Some(_), .. }));
            let mut pick = Rng::new(seed);
            for _ in 0..5 {
                let at = draws[pick.below(draws.len() as u32) as usize];
                let Event::Drew { player, .. } = log.events[at] else { unreachable!() };
                let baron = Event::Drew { player, card: Some(id::BARON) };
                assert_eq!(
                    replay(&with(&log, at, baron)),
                    Err(Mismatch::Draw { at, logged: id::BARON }),
                    "seed {seed}"
                );
            }
            let at = draws[pick.below(10) as usize];
            assert!(at < 10, "the setup's draws come first");
            let Event::Drew { player, .. } = log.events[at] else { unreachable!() };
            let silver = Event::Drew { player, card: Some(id::SILVER) };
            assert_eq!(replay(&with(&log, at, silver)), Err(Mismatch::Draw { at, logged: id::SILVER }), "seed {seed}");
        }
    }

    /// A top card logged as a draw, or a draw logged as a top card, is reported at its position;
    /// so is an outcome of the other player.
    #[test]
    fn a_draw_where_a_top_card_was_asked_is_reported() {
        for seed in 0..20 {
            let (log, _) = recorded(seed, Agent::Uniform);
            let at = positions(&log, |e| matches!(e, Event::Top { .. }))[0];
            let Event::Top { player, card } = log.events[at] else { unreachable!() };
            assert_eq!(replay(&with(&log, at, Event::Drew { player, card })), Err(Mismatch::Event { at }));
            assert_eq!(
                replay(&with(&log, at, Event::Top { player: player.other(), card })),
                Err(Mismatch::Event { at })
            );
            let at = *positions(&log, |e| matches!(e, Event::Drew { .. })).last().expect("draws");
            let Event::Drew { player, card } = log.events[at] else { unreachable!() };
            assert_eq!(replay(&with(&log, at, Event::Top { player, card })), Err(Mismatch::Event { at }));
        }
    }

    /// A choice the engine does not offer, or one logged for another actor, is reported at its
    /// position; a chance outcome where a choice is due too.
    #[test]
    fn a_choice_that_does_not_fit_is_reported() {
        for seed in 0..20 {
            let (log, _) = recorded(seed, Agent::Uniform);
            let choices = positions(&log, |e| matches!(e, Event::Choice { .. }));
            let at = choices[choices.len() / 2];
            let Event::Choice { actor, .. } = log.events[at] else { unreachable!() };
            let bad = Choice::Card(id::BARON);
            assert_eq!(
                replay(&with(&log, at, Event::Choice { actor, choice: bad })),
                Err(Mismatch::Choice { at, illegal: Illegal::NotOffered(bad) })
            );
            let Event::Choice { choice, .. } = log.events[at] else { unreachable!() };
            assert_eq!(
                replay(&with(&log, at, Event::Choice { actor: actor.other(), choice })),
                Err(Mismatch::Event { at })
            );
            let fate = Event::Fate { deck: FateDeck::Boons, index: 0 };
            assert_eq!(replay(&with(&log, at, fate)), Err(Mismatch::Event { at }));
        }
    }

    #[test]
    fn a_log_that_ends_early_or_goes_on_is_reported() {
        let (log, _) = recorded(3, Agent::Uniform);
        let n = log.events.len();
        let short = GameLog { events: log.events[..n - 1].to_vec(), ..log.clone() };
        assert!(matches!(replay(&short), Err(Mismatch::Length { at }) if at == n - 1), "{:?}", replay(&short));
        let mut events = log.events.clone();
        events.push(Event::Choice { actor: Player::P0, choice: Choice::Stop });
        assert_eq!(replay(&GameLog { events, ..log.clone() }), Err(Mismatch::Length { at: n }));
        let none = GameLog { events: Vec::new(), ..log };
        assert_eq!(replay(&none), Err(Mismatch::Length { at: 0 }));
    }

    /// Boon and Hex outcomes: a logged one still in the pile is the answer; one not in the pile,
    /// or of the other pile, is reported. No card the engine runs asks yet, so the script is
    /// asked directly.
    #[test]
    fn a_boon_or_hex_is_answered_from_the_log_and_a_wrong_one_is_reported() {
        let events = [Event::Fate { deck: FateDeck::Boons, index: 3 }, Event::Fate { deck: FateDeck::Hexes, index: 5 }];
        let mut script = Script::new(&events, Rng::new(1));
        assert_eq!(script.fate(FateDeck::Boons, 0b1000), 3);
        assert_eq!(script.fate(FateDeck::Hexes, 0b10_0000), 5);
        assert_eq!(script.mismatch(), None);
        let mut script = Script::new(&events, Rng::new(1));
        script.fate(FateDeck::Boons, 0b0111);
        assert_eq!(script.mismatch(), Some(&Mismatch::Event { at: 0 }));
        let mut script = Script::new(&events[1..], Rng::new(1));
        script.fate(FateDeck::Boons, 0b10_0000);
        assert_eq!(script.mismatch(), Some(&Mismatch::Event { at: 0 }));
        let mut recorded = Vec::new();
        let mut rng = Rng::new(9);
        let index = Recorder { inner: &mut rng, events: &mut recorded }.fate(FateDeck::Hexes, 0b1010);
        assert_eq!(recorded, [Event::Fate { deck: FateDeck::Hexes, index }]);
    }
}
