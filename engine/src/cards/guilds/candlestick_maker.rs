//! An Action, a Buy and a Coffers (CornucopiaGuilds-2024 p.4).

use crate::card::prelude::*;

pub(crate) struct CandlestickMaker;

impl Behavior for CandlestickMaker {
    const ID: CardId = id::CANDLESTICK_MAKER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, CandlestickMaker>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_buys(1);
    p.add_coffers(me.owner(), 1);
}

frames!(CandlestickMaker => enum Frame {});
