//! A Project: one more Action at the start of each of its owner's turns
//! (Dominion-Renaissance-Rules p.8).

use crate::card::prelude::*;

pub(crate) struct Barracks;

impl Behavior for Barracks {
    const ID: CardId = id::BARRACKS;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Owned, optional: false, fire }];
}

fn fire(h: Hook<'_, Barracks>, _: Fired) {
    h.plan().add_actions(1);
}

frames!(Barracks => enum Frame {});
