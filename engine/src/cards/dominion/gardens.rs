//! At game end, one point per full ten cards the owner has, wherever they are: hand, deck,
//! discard pile, in play, on mats, or set aside (Dominion2nd p.12, Dominion-Adventures-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Gardens;

impl Behavior for Gardens {
    const ID: CardId = id::GARDENS;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    (s.owned(p) / 10) as i16
}

frames!(Gardens => enum Frame {});
