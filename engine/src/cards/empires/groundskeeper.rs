//! A card and an Action; for the rest of the turn a victory token for each Victory card its player
//! gains (`docs/rules/cards/empires.md`, Groundskeeper). The effect stays when the card leaves play.

use crate::card::prelude::*;

pub(crate) struct Groundskeeper;

impl Behavior for Groundskeeper {
    const ID: CardId = id::GROUNDSKEEPER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Groundskeeper>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.each_time(me.owner(), When::Gain, VictoryGained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct VictoryGained;

impl Later<Groundskeeper> for VictoryGained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|card| s.types_of(card).has(Types::VICTORY))
    }

    fn resume(self, h: Hook<'_, Groundskeeper>, f: Fired) {
        h.plan().add_vp(f.player, 1);
    }
}

frames!(Groundskeeper => enum Frame {
    each VictoryGained(VictoryGained),
});
holds!(VictoryGained {});
