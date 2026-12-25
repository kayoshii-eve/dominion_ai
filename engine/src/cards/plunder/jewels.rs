//! Three coins and a Buy (DomPlunder p.9).
//! Missing, so no game but one of `Kingdom::on_trial` has it: at the start of the next turn it goes from
//! play to the bottom of the deck. That needs a later effect that moves its own host, and a move to
//! the bottom of a deck.

use crate::card::prelude::*;

pub(crate) struct Jewels;

impl Behavior for Jewels {
    const ID: CardId = id::JEWELS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Jewels>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.add_buys(1);
}

frames!(Jewels => enum Frame {});
