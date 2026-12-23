//! An Action for two coins. Gained or trashed, on any turn, it gives its gainer or trasher the Flag
//! (Dominion-Renaissance-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct FlagBearer;

impl Behavior for FlagBearer {
    const ID: CardId = id::FLAG_BEARER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = &[Companion::Artifact(Artifact::Flag)];
    const TRIGGERS: &'static [Trigger<Self>] = &[
        Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: moved },
        Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: moved },
    ];
}

fn play(h: Hook<'_, FlagBearer>, _: Me) {
    h.plan().add_coins(2);
}

fn moved(h: Hook<'_, FlagBearer>, f: Fired) {
    h.plan().take_artifact(f.player, Artifact::Flag);
}

frames!(FlagBearer => enum Frame {});
