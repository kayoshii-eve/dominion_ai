//! Two cards. Gained, at any time, two Villagers for whoever gained it
//! (Dominion-Renaissance-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct Lackeys;

impl Behavior for Lackeys {
    const ID: CardId = id::LACKEYS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Lackeys>, me: Me) {
    h.plan().draw(me.owner(), 2);
}

fn gained(h: Hook<'_, Lackeys>, f: Fired) {
    h.plan().add_villagers(f.player, 2);
}

frames!(Lackeys => enum Frame {});
