use crate::card::prelude::*;

pub(crate) struct Festival;

impl Behavior for Festival {
    const ID: CardId = id::FESTIVAL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Festival>, me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.add_buys(1);
    p.add_coins(2);
}

frames!(Festival => enum Frame {});
