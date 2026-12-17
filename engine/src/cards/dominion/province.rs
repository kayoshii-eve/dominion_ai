use crate::card::prelude::*;

pub(crate) struct Province;

impl Behavior for Province {
    const ID: CardId = id::PROVINCE;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    6
}

frames!(Province => enum Frame {});
