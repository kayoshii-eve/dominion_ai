//! The card queues the turn. Everything the possessed turn changes (who decides, where gains
//! go, trashed cards set aside, what the possessor sees) is turn structure, each in one place:
//! `State::actor`, the gain step, the trash step, `State::observe`.

use crate::card::prelude::*;
use crate::turn::TurnKind;

pub(crate) struct Possession;

impl Behavior for Possession {
    const ID: CardId = id::POSSESSION;
    const PLAY: Option<PlayFn> = Some(play);
}

fn play(h: Hook<'_>, me: Me) {
    let kind = TurnKind::Possessed { by: me.owner };
    h.plan().extra_turn(ExtraTurn { player: me.owner.other(), kind });
}

frames!(Possession => enum Frame {});
