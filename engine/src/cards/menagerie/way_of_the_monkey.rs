//! A Way. One Buy and one coin in place of the played card's own instructions (the saved
//! Japanese wiki page on the expansion).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMonkey;

impl Behavior for WayOfTheMonkey {
    const ID: CardId = id::WAY_OF_THE_MONKEY;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheMonkey>, _me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(1);
}

frames!(WayOfTheMonkey => enum Frame {});
