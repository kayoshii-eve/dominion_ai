//! Recording and replay.
//!
//! A game is its kingdom, its choices, and its chance outcomes. Forced decisions are not logged
//! because the engine answers them itself. With chance outcomes recorded, replay needs no seed;
//! with a seed instead, replay re-draws them from `Rng`.

use crate::chance::{Chance, DrawEvent, DrawPick, FateDeck, Rng};
use crate::decision::{Choice, Illegal};
use crate::ids::{CardId, Player};
use crate::setup::{Kingdom, SetupError};
use crate::state::{Rules, State};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Choice { actor: Player, choice: Choice },
    Drew { player: Player, card: CardId },
    Fate { deck: FateDeck, index: u8 },
}

#[derive(Clone, Debug)]
pub struct GameLog {
    pub kingdom: Kingdom,
    /// Part of the game: replay must take single-choice decisions the same way (G7).
    pub rules: Rules,
    /// Players whose ordinary draws the log does not show. The site's log shows the other
    /// player's draws only when they were public (the user's answer, 2026-12-16).
    pub unlogged_draws: [bool; Player::COUNT],
    /// Draws the log does not show are made with this generator (G5).
    pub fallback_seed: u64,
    pub events: Vec<Event>,
}

/// Wraps a `Chance` and appends each outcome to a log.
pub struct Recorder<'a> {
    pub inner: &'a mut dyn Chance,
    pub events: &'a mut Vec<Event>,
}

impl Chance for Recorder<'_> {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        todo!("pick = inner.card(ev); push Drew; pick")
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        todo!()
    }
}

/// Answers chance from a log, in order. A human log's draw lines become `Drew` events through a
/// parser outside the engine (a developer tool).
pub struct Script<'a> {
    events: &'a [Event],
    at: usize,
    mismatch: Option<Mismatch>,
    /// Answers the draws of players in `unlogged` that the log does not show (G5).
    fallback: Rng,
    unlogged: [bool; Player::COUNT],
}

impl<'a> Script<'a> {
    pub fn new(events: &'a [Event]) -> Script<'a> {
        Script::with_fallback(events, [false; Player::COUNT], Rng::new(0))
    }

    /// A script for a log that omits some players' draws: those draws come from `fallback`, and
    /// a later event that shows such a card is checked against what the engine holds.
    pub fn with_fallback(events: &'a [Event], unlogged: [bool; Player::COUNT], fallback: Rng) -> Script<'a> {
        Script { events, at: 0, mismatch: None, fallback, unlogged }
    }

    /// The next logged choice, skipping chance events (they are consumed by `card`).
    pub fn next_choice(&mut self) -> Option<Choice> {
        todo!()
    }

    pub fn mismatch(&self) -> Option<&Mismatch> {
        self.mismatch.as_ref()
    }
}

/// `Chance` cannot fail, so a script that cannot answer records the mismatch, answers with any
/// card the pool holds, and the replay loop stops at its next check.
impl Chance for Script<'_> {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        todo!("next event Drew for ev.player() with a card ev.find() accepts; an unlogged player's draw without one: fallback")
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        todo!()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mismatch {
    Setup(SetupError),
    /// The log's card is not in the deck the engine draws from.
    Draw {
        at: usize,
        logged: CardId,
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

pub fn replay(log: &GameLog) -> Result<State, Mismatch> {
    let mut script = Script::with_fallback(&log.events, log.unlogged_draws, Rng::new(log.fallback_seed));
    let mut s = log.kingdom.start(log.rules, &mut script).map_err(Mismatch::Setup)?;
    while s.decision().is_some() {
        let at = script.at;
        let c = script.next_choice().ok_or(Mismatch::Length { at })?;
        s.step(c, &mut script).map_err(|illegal| Mismatch::Choice { at, illegal })?;
        if let Some(m) = script.mismatch() {
            return Err(m.clone());
        }
    }
    Ok(s)
}
