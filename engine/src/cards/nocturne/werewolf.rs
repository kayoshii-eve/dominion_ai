//! Playable in the Action phase or at Night. In the Action phase, three cards. At Night, one
//! Hex is turned over and every other player it is not blocked for follows that same Hex
//! (Dominion-Nocturne-Rules p.3, p.8). It is an Attack in either phase, so the reaction window
//! opens when it is played.

use crate::card::prelude::*;

pub(crate) struct Werewolf;

impl Behavior for Werewolf {
    const ID: CardId = id::WEREWOLF;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Werewolf>, me: Me) {
    let night = h.state().phase() == Phase::Night;
    let mut p = h.plan();
    if night {
        p.hex_others(me);
    } else {
        p.draw(me.owner(), 3);
    }
}

frames!(Werewolf => enum Frame {});
