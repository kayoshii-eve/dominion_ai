//! One more Buy (Dominion-Rules-DarkAges p.10).

use crate::card::prelude::*;

pub(crate) struct RuinedMarket;

impl Behavior for RuinedMarket {
    const ID: CardId = id::RUINED_MARKET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RuinedMarket>, _me: Me) {
    h.plan().add_buys(1);
}

frames!(RuinedMarket => enum Frame {});
