//! An Event: its buyer gains a Loot (`docs/rules/cards/plunder.md`, Looting).

use crate::card::prelude::*;

pub(crate) struct Looting;

impl Behavior for Looting {
    const ID: CardId = id::LOOTING;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const COMPANIONS: &'static [Companion] = LOOT;
}

fn buy(h: Hook<'_, Looting>, buyer: Player) {
    let loots = loot_pile(h.state());
    h.plan().gain_top(buyer, loots, GainTo::Discard);
}

frames!(Looting => enum Frame {});
