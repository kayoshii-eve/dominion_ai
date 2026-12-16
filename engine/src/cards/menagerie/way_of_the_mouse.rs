//! A Way. At setup an unused Action kingdom card costing two or three coins is set aside. Using
//! this Way instead of a played card's instructions plays that set-aside card, which stays set
//! aside and cannot move itself (Dominion-Menagerie-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMouse;

impl Behavior for WayOfTheMouse {
    const ID: CardId = id::WAY_OF_THE_MOUSE;
    const WAY: Option<PlayFn> = Some(way);
}

fn way(h: Hook<'_>, me: Me) {
    h.plan().play_aside(me);
}

frames!(WayOfTheMouse => enum Frame {});
