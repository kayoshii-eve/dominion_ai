//! Two cards, two Actions and one Debt (`docs/rules/cards/rising_sun.md`, Litter).

use crate::card::prelude::*;

pub(crate) struct Litter;

impl Behavior for Litter {
    const ID: CardId = id::LITTER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Litter>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(2);
    p.take_debt(1);
}

frames!(Litter => enum Frame {});
