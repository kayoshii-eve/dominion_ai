//! A point less. It can be played only where it is a Treasure (Charlatan): for a coin.

use crate::card::prelude::*;

pub(crate) struct Curse;

impl Behavior for Curse {
    const ID: CardId = id::CURSE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn play(h: Hook<'_, Curse>, _me: Me) {
    h.plan().add_coins(1);
}

fn score(_s: &State, _p: Player) -> i16 {
    -1
}

frames!(Curse => enum Frame {});
