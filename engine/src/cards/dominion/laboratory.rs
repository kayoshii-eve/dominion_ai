use crate::card::prelude::*;

pub(crate) struct Laboratory;

impl Behavior for Laboratory {
    const ID: CardId = id::LABORATORY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Laboratory>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(1);
}

frames!(Laboratory => enum Frame {});
