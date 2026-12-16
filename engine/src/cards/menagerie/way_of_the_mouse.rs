//! A Way. At setup a kingdom Action left out of this game's kingdom, priced at two or three
//! coins, is put aside. Choosing this Way in place of a played card's own instructions plays the card put
//! aside, which does not move and cannot move itself (Dominion-Menagerie-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMouse;

impl Behavior for WayOfTheMouse {
    const ID: CardId = id::WAY_OF_THE_MOUSE;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

/// Its hooks play a card.
impl PlaysCards for WayOfTheMouse {}

fn way(h: Hook<'_, WayOfTheMouse>, me: Me) {
    h.plan().play_aside(me);
}

frames!(WayOfTheMouse => enum Frame {});
