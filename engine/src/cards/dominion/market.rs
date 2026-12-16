use crate::card::prelude::*;

pub(crate) struct Market;

impl Behavior for Market {
    const ID: CardId = id::MARKET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Market>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_buys(1);
    p.add_coins(1);
}

frames!(Market => enum Frame {});
