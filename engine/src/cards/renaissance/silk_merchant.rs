//! Two cards and a Buy. Gained or trashed, at any time, a Coffers and a Villager for whoever
//! did it (Dominion-Renaissance-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct SilkMerchant;

impl Behavior for SilkMerchant {
    const ID: CardId = id::SILK_MERCHANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] = &[
        Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: moved },
        Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: moved },
    ];
}

fn play(h: Hook<'_, SilkMerchant>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_buys(1);
}

fn moved(h: Hook<'_, SilkMerchant>, f: Fired) {
    let mut p = h.plan();
    p.add_coffers(f.player, 1);
    p.add_villagers(f.player, 1);
}

frames!(SilkMerchant => enum Frame {});
