//! The receiver gains a Will-o'-Wisp. That pile sits outside the Supply; Druid's `COMPANIONS`
//! and the Fate cards bring it into the game.

use crate::card::prelude::*;

pub(crate) struct TheSwampsGift;

impl Behavior for TheSwampsGift {
    const ID: CardId = id::THE_SWAMPS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheSwampsGift>, p: Player) {
    if let Some(wisp) = h.state().slot_of(id::WILL_O_WISP) {
        h.plan().gain(p, wisp, GainTo::Discard);
    }
}

frames!(TheSwampsGift => enum Frame {});
