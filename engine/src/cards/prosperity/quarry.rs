//! A coin; for the rest of the turn a card that is an Action costs two coins less, never below 0. Each
//! play counts, also once the Quarry has left play (Prosperity-2022 p.6).

use crate::card::prelude::*;

pub(crate) struct Quarry;

impl Behavior for Quarry {
    const ID: CardId = id::QUARRY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Quarry>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.lower_action_costs(2);
}

frames!(Quarry => enum Frame {});
