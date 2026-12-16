//! Four cards and one more Buy for the player; the other player draws one card, wanted or not
//! (Dominion2nd p.12). Not an Attack, so no reaction window.

use crate::card::prelude::*;

pub(crate) struct CouncilRoom;

impl Behavior for CouncilRoom {
    const ID: CardId = id::COUNCIL_ROOM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, CouncilRoom>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 4);
    p.add_buys(1);
    p.draw(me.owner().other(), 1);
}

frames!(CouncilRoom => enum Frame {});
