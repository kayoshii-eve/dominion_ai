//! A card, an Action, a Buy and two coins. Nobody buys it with a Copper in play (Prosperity-2022 p.5).

use crate::card::prelude::*;

pub(crate) struct GrandMarket;

impl Behavior for GrandMarket {
    const ID: CardId = id::GRAND_MARKET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const MAY_BUY: Option<MayBuyFn> = Some(may_buy);
}

fn play(h: Hook<'_, GrandMarket>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_buys(1);
    p.add_coins(2);
}

fn may_buy(s: &State, buyer: Player) -> bool {
    s.slot_of(id::COPPER).is_none_or(|copper| s.count(Loc::InPlay(buyer), copper) == 0)
}

frames!(GrandMarket => enum Frame {});
