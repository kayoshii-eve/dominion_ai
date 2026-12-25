//! Tracker's Heirloom: a coin and a Buy (Dominion-Nocturne-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct Pouch;

impl Behavior for Pouch {
    const ID: CardId = id::POUCH;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Pouch>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.add_buys(1);
}

frames!(Pouch => enum Frame {});
