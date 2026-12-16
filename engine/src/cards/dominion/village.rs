use crate::card::prelude::*;

pub(crate) struct Village;

impl Behavior for Village {
    const ID: CardId = id::VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Village>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
}

frames!(Village => enum Frame {});
