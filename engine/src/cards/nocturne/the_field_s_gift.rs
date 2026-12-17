//! One more Action and one coin. Kept in front of the receiver until Clean-up
//! (Dominion-Nocturne-Rules p.3).

use crate::card::prelude::*;

pub(crate) struct TheFieldsGift;

impl Behavior for TheFieldsGift {
    const ID: CardId = id::THE_FIELDS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
    const KEEP_UNTIL_CLEANUP: bool = true;
}

fn receive(h: Hook<'_, TheFieldsGift>, _p: Player) {
    let mut plan = h.plan();
    plan.add_actions(1);
    plan.add_coins(1);
}

frames!(TheFieldsGift => enum Frame {});
