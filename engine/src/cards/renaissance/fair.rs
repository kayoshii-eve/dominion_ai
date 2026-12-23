//! A Project: one more Buy at the start of each of its owner's turns
//! (Dominion-Renaissance-Rules p.8).

use crate::card::prelude::*;

pub(crate) struct Fair;

impl Behavior for Fair {
    const ID: CardId = id::FAIR;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Owned, optional: false, fire }];
}

fn fire(h: Hook<'_, Fair>, _: Fired) {
    h.plan().add_buys(1);
}

frames!(Fair => enum Frame {});
