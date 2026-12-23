//! A Way. One Action and one coin in place of the played card's own instructions (the saved
//! Japanese wiki page on the expansion).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMule;

impl Behavior for WayOfTheMule {
    const ID: CardId = id::WAY_OF_THE_MULE;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheMule>, _me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_coins(1);
}

frames!(WayOfTheMule => enum Frame {});
