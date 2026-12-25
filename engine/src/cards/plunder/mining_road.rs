//! An Action, a Buy and two coins; once this turn, when its player gains a Treasure, they may play it
//! (DomPlunder p.6). A gain they leave alone does not use it (Q-0760).

use crate::card::prelude::*;

pub(crate) struct MiningRoad;

impl Behavior for MiningRoad {
    const ID: CardId = id::MINING_ROAD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, MiningRoad>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_buys(1);
    p.add_coins(2);
    p.once_this_turn(me.owner(), When::Gain, TreasureGained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TreasureGained;

impl Later<MiningRoad> for TreasureGained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.lies && f.moved.is_some_and(|card| s.types_of(card).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, MiningRoad>, _f: Fired) {
        h.plan().play_moved();
    }
}

frames!(MiningRoad => enum Frame {
    each TreasureGained(TreasureGained),
});
holds!(TreasureGained {});
