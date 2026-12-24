//! An Event: gain an Action or Treasure costing up to eight, with no Potion or Debt in its cost,
//! and take as much Debt as it costs (`docs/rules/cards/rising_sun.md`, Credit). The cost is read
//! when the card is chosen, before the gain can change one. No card to gain, no Debt.

use crate::card::prelude::*;

pub(crate) struct Credit;

impl Behavior for Credit {
    const ID: CardId = id::CREDIT;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Credit>, buyer: Player) {
    h.plan().ask(GainOne { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainOne {
    buyer: Player,
}

impl Decide<Credit> for GainOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let t = s.types_of(card);
        (t.has(Types::ACTION) || t.has(Types::TREASURE)) && s.cost_of(card).le(Cost::coins(8))
    }

    fn resume(self, h: Hook<'_, Credit>, card: Slot) {
        let debt = h.state().cost_of(card).coins;
        let mut p = h.plan();
        p.gain(self.buyer, card, GainTo::Discard);
        p.take_debt(debt);
    }
}

frames!(Credit => enum Frame {
    ask GainOne(GainOne),
});
holds!(GainOne { buyer });
