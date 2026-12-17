use crate::card::prelude::*;

pub(crate) struct Curse;

impl Behavior for Curse {
    const ID: CardId = id::CURSE;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    -1
}

frames!(Curse => enum Frame {});
