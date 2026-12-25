//! A coin and a Buy. Whoever trashes it gains a Loot, whatever trashed it (DomPlunder p.5).

use crate::card::prelude::*;

pub(crate) struct JewelledEgg;

impl Behavior for JewelledEgg {
    const ID: CardId = id::JEWELLED_EGG;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
    const COMPANIONS: &'static [Companion] = LOOT;
}

fn play(h: Hook<'_, JewelledEgg>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.add_buys(1);
}

fn trashed(h: Hook<'_, JewelledEgg>, f: Fired) {
    let loots = loot_pile(h.state());
    h.plan().gain_top(f.player, loots, GainTo::Discard);
}

frames!(JewelledEgg => enum Frame {});
