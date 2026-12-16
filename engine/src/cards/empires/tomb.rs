//! A Landmark. Each time a player trashes a card, that player takes one victory token, on any
//! player's turn and for any card trashed (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct Tomb;

impl Behavior for Tomb {
    const ID: CardId = id::TOMB;
    const TRIGGERS: &'static [Trigger<Self>] = &[Trigger {
        when: When::Trash,
        live: Live::Table,
        optional: false,
        fire,
    }];
}

fn fire(h: Hook<'_, Tomb>, f: Fired) {
    h.plan().add_vp(f.player, 1);
}

frames!(Tomb => enum Frame {});
