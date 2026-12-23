//! Played at Night: its player draws two cards at the start of their next turn. It is gained to the
//! hand (Dominion-Nocturne-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct DenOfSin;

impl Behavior for DenOfSin {
    const ID: CardId = id::DEN_OF_SIN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GAINED_TO: GainTo = GainTo::Hand;
}

fn play(h: Hook<'_, DenOfSin>, me: Me) {
    h.plan().at_next_turn(me, NextTurn);
}

/// `f.player` is the owner of the Den of Sin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<DenOfSin> for NextTurn {
    fn resume(self, h: Hook<'_, DenOfSin>, f: Fired) {
        h.plan().draw(f.player, 2);
    }
}

frames!(DenOfSin => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});
