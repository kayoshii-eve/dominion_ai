//! Played: two cards, two more Actions. Gained, it draws each other player a card
//! (Dominion-Adventures-Rules p.13).

use crate::card::prelude::*;

pub(crate) struct LostCity;

impl Behavior for LostCity {
    const ID: CardId = id::LOST_CITY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, LostCity>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(2);
}

fn gained(h: Hook<'_, LostCity>, f: Fired) {
    h.plan().draw(f.player.other(), 1);
}

frames!(LostCity => enum Frame {});
