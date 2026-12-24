//! Worth two points for each Castle its owner has, itself included (Dominion-Empires-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct KingsCastle;

impl Behavior for KingsCastle {
    const ID: CardId = id::KINGS_CASTLE;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    2 * s.owned_printed(p, Types::CASTLE) as i16
}

frames!(KingsCastle => enum Frame {});
