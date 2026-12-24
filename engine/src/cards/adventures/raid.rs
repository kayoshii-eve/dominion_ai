//! An Event: a Silver for each Silver its buyer has in play, counted before the first is gained,
//! then the other player takes the -1 Card token (`docs/rules/cards/adventures.md`, Raid). No
//! Attack.

use crate::card::prelude::*;

pub(crate) struct Raid;

impl Behavior for Raid {
    const ID: CardId = id::RAID;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Raid>, buyer: Player) {
    let silvers = h.state().slot_of(id::SILVER).map_or(0, |k| h.state().count(Loc::InPlay(buyer), k));
    let mut p = h.plan();
    p.then(Gains { buyer, left: silvers });
    p.give_minus_card(buyer.other());
}

/// One gain at a time, so a gain's window has a short stack below it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gains {
    buyer: Player,
    left: u8,
}

impl Then<Raid> for Gains {
    fn resume(self, h: Hook<'_, Raid>) {
        let Some(silver) = h.state().slot_of(id::SILVER).filter(|_| self.left > 0) else { return };
        let mut p = h.plan();
        p.gain(self.buyer, silver, GainTo::Discard);
        p.then(Gains { left: self.left - 1, ..self });
    }
}

frames!(Raid => enum Frame {
    then Gains(Gains),
});
holds!(Gains { buyer, left });
