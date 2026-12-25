//! A Treasure of two coins and a Buy. Gained, at any time, two Coffers for whoever gained it
//! (Dominion-Renaissance-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct Spices;

impl Behavior for Spices {
    const ID: CardId = id::SPICES;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Spices>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.add_buys(1);
}

fn gained(h: Hook<'_, Spices>, f: Fired) {
    h.plan().add_coffers(f.player, 2);
}

frames!(Spices => enum Frame {});
