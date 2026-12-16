use crate::card::prelude::*;

pub(crate) struct Duchy;

impl Behavior for Duchy {
    const ID: CardId = id::DUCHY;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    3
}

frames!(Duchy => enum Frame {});
