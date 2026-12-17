//! Three coins; one while Envious holds this turn (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Gold;

impl Behavior for Gold {
    const ID: CardId = id::GOLD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Gold>, _me: Me) {
    let coins = if h.state().turn_has(Flag::EnviousTreasure) { 1 } else { 3 };
    h.plan().add_coins(coins);
}

frames!(Gold => enum Frame {});
