//! Played: one card, two more Actions. Gained, it brings a second Port, which brings none
//! (Dominion-Adventures-Rules p.14, the supplied page on the 2022 errata).

use crate::card::prelude::*;

pub(crate) struct Port;

impl Behavior for Port {
    const ID: CardId = id::PORT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Port>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
}

fn gained(h: Hook<'_, Port>, f: Fired) {
    if let Some(port) = f.moved {
        h.plan().gain_plain(f.player, port, GainTo::Discard);
    }
}

frames!(Port => enum Frame {});
