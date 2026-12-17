//! One more Buy and one coin. Kept in front of the receiver until Clean-up
//! (Dominion-Nocturne-Rules p.3).

use crate::card::prelude::*;

pub(crate) struct TheForestsGift;

impl Behavior for TheForestsGift {
    const ID: CardId = id::THE_FORESTS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
    const KEEP_UNTIL_CLEANUP: bool = true;
}

fn receive(h: Hook<'_, TheForestsGift>, _p: Player) {
    let mut plan = h.plan();
    plan.add_buys(1);
    plan.add_coins(1);
}

frames!(TheForestsGift => enum Frame {});
