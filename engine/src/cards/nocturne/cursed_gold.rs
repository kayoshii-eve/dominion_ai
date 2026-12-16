//! A Treasure worth three coins whose play also gains its owner a Curse. Not playing it avoids
//! the Curse (Dominion-Nocturne-Rules p.9), so "play all Treasures" leaves it in hand.

use crate::card::prelude::*;

pub(crate) struct CursedGold;

impl Behavior for CursedGold {
    const ID: CardId = id::CURSED_GOLD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, CursedGold>, me: Me) {
    let curse = h.state().slot_of(id::CURSE);
    let mut p = h.plan();
    p.add_coins(3);
    if let Some(curse) = curse {
        p.gain(me.owner(), curse, GainTo::Discard);
    }
}

frames!(CursedGold => enum Frame {});
