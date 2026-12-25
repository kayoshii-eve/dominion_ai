//! A card (Dominion-Rules-DarkAges p.10).

use crate::card::prelude::*;

pub(crate) struct RuinedLibrary;

impl Behavior for RuinedLibrary {
    const ID: CardId = id::RUINED_LIBRARY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RuinedLibrary>, me: Me) {
    h.plan().draw(me.owner(), 1);
}

frames!(RuinedLibrary => enum Frame {});
