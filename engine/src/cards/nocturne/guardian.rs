//! Played at Night: until its player's next turn no Attack affects them; at the start of that turn, one
//! coin. It is gained to the hand (`docs/rules/cards/nocturne.md`, Guardian).

use crate::card::prelude::*;

pub(crate) struct Guardian;

impl Behavior for Guardian {
    const ID: CardId = id::GUARDIAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GAINED_TO: GainTo = GainTo::Hand;
}

fn play(h: Hook<'_, Guardian>, me: Me) {
    let mut p = h.plan();
    p.unaffected_until_next_turn(me);
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Guardian> for NextTurn {
    fn resume(self, h: Hook<'_, Guardian>, _: Fired) {
        h.plan().add_coins(1);
    }
}

frames!(Guardian => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});
