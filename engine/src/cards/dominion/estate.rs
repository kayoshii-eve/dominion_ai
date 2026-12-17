use crate::card::prelude::*;

pub(crate) struct Estate;

impl Behavior for Estate {
    const ID: CardId = id::ESTATE;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    1
}

frames!(Estate => enum Frame {});
