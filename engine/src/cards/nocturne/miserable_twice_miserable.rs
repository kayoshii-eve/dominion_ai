//! One State card with two sides that only matters at game end: minus two points for a player
//! holding Miserable, minus four for Twice Miserable (Dominion-Nocturne-Rules p.11). `SCORE` of a
//! State is counted once per player who holds it.

use crate::card::prelude::*;

pub(crate) struct MiserableTwiceMiserable;

impl Behavior for MiserableTwiceMiserable {
    const ID: CardId = id::MISERABLE_TWICE_MISERABLE;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    if s.holds_state(p, StateCard::TwiceMiserable) {
        -4
    } else if s.holds_state(p, StateCard::Miserable) {
        -2
    } else {
        0
    }
}

frames!(MiserableTwiceMiserable => enum Frame {});
