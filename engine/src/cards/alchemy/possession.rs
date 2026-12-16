//! The card queues the turn. Everything the possessed turn changes (who decides, where gains
//! go, trashed cards set aside, what the possessor sees) is turn structure, each in one place:
//! `State::actor`, the gain step, the trash step, `State::observe`.

use crate::card::prelude::*;

pub(crate) struct Possession;

impl Behavior for Possession {
    const ID: CardId = id::POSSESSION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Possession>, me: Me) {
    h.plan().extra_turn(me.owner().other(), TurnKind::Possessed);
}

frames!(Possession => enum Frame {});
