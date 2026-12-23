//! An Artifact: a coin at the start of each of its holder's turns (Dominion-Renaissance-Rules
//! p.7). The card that gives it, Treasurer, does not run yet: no game has it, and its tests put it
//! in a player's hands. It is the one Artifact that acts through a window.

use crate::card::prelude::*;

pub(crate) struct Key;

impl Behavior for Key {
    const ID: CardId = id::KEY;
    const TRIGGERS: &'static [Trigger<Self>] = &[Trigger {
        when: When::StartOfTurn,
        live: Live::Held(Held::Artifact(Artifact::Key)),
        optional: false,
        fire,
    }];
}

fn fire(h: Hook<'_, Key>, _: Fired) {
    h.plan().add_coins(1);
}

frames!(Key => enum Frame {});
