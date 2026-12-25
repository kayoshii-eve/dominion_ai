//! An Event: one more Buy, and the next time its buyer gains an Action card this turn, they gain a
//! copy of it from the Supply (DomPlunder p.11). Bought three times, that one gain brings three.

use crate::card::prelude::*;

pub(crate) struct Mirror;

impl Behavior for Mirror {
    const ID: CardId = id::MIRROR;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Mirror>, buyer: Player) {
    let mut p = h.plan();
    p.add_buys(1);
    p.next_time_this_turn(buyer, When::Gain, ActionGained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ActionGained;

impl Later<Mirror> for ActionGained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|card| s.types_of(card).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Mirror>, f: Fired) {
        if let Some(card) = f.moved.filter(|&card| h.state().in_supply(card)) {
            h.plan().gain(f.player, card, GainTo::Discard);
        }
    }
}

frames!(Mirror => enum Frame {
    each ActionGained(ActionGained),
});
holds!(ActionGained {});
