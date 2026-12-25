//! Played at Night: a card and an Action at the start of its player's next turn. It is gained to
//! the hand (Dominion-Nocturne-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct GhostTown;

impl Behavior for GhostTown {
    const ID: CardId = id::GHOST_TOWN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GAINED_TO: GainTo = GainTo::Hand;
}

fn play(h: Hook<'_, GhostTown>, me: Me) {
    h.plan().at_next_turn(me, NextTurn);
}

/// `f.player` is the owner of the Ghost Town.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<GhostTown> for NextTurn {
    fn resume(self, h: Hook<'_, GhostTown>, f: Fired) {
        let mut p = h.plan();
        p.draw(f.player, 1);
        p.add_actions(1);
    }
}

frames!(GhostTown => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});
