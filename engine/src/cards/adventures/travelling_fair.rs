//! An Event: two more Buys, and for the rest of the turn its buyer may put a card they gain onto
//! their deck (Dominion-Adventures-Rules p.19).

use crate::card::prelude::*;
use crate::cards::menagerie::way_of_the_seal::may_deck;

pub(crate) struct TravellingFair;

impl Behavior for TravellingFair {
    const ID: CardId = id::TRAVELLING_FAIR;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, TravellingFair>, buyer: Player) {
    let mut p = h.plan();
    p.add_buys(2);
    p.each_time(buyer, When::Gain, Gained);
}

may_deck!(TravellingFair);

frames!(TravellingFair => enum Frame {
    each Gained(Gained),
    ask Put(Put),
});
