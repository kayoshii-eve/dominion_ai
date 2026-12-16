//! A Treasure that makes one Potion to spend this turn instead of coins (Dominion-Alchemy-Rules p.2).

use crate::card::prelude::*;

pub(crate) struct Potion;

impl Behavior for Potion {
    const ID: CardId = id::POTION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Potion>, me: Me) {
    h.plan().add_potions(1);
}

frames!(Potion => enum Frame {});
