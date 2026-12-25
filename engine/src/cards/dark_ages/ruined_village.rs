//! One more Action (Dominion-Rules-DarkAges p.10).

use crate::card::prelude::*;

pub(crate) struct RuinedVillage;

impl Behavior for RuinedVillage {
    const ID: CardId = id::RUINED_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RuinedVillage>, _me: Me) {
    h.plan().add_actions(1);
}

frames!(RuinedVillage => enum Frame {});
