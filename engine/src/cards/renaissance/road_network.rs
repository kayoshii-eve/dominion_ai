//! A Project: each time the other player gains a Victory card, its owner draws a card
//! (`docs/rules/cards/renaissance.md`, Road Network).

use crate::card::prelude::*;

pub(crate) struct RoadNetwork;

impl Behavior for RoadNetwork {
    const ID: CardId = id::ROAD_NETWORK;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, RoadNetwork>, buyer: Player) {
    h.plan().watch_others_for_good(buyer, Gained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained;

impl Later<RoadNetwork> for Gained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|k| s.types_of(k).has(Types::VICTORY))
    }

    fn resume(self, h: Hook<'_, RoadNetwork>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

frames!(RoadNetwork => enum Frame {
    each Gained(Gained),
});
holds!(Gained {});
