//! Two coins; one while Envious holds this turn (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Silver;

impl Behavior for Silver {
    const ID: CardId = id::SILVER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Silver>, _me: Me) {
    let coins = if h.state().turn_has(Flag::EnviousTreasure) { 1 } else { 2 };
    h.plan().add_coins(coins);
}

frames!(Silver => enum Frame {});
