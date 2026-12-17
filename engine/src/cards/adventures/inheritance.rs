//! An Event a player can buy once per game. The player picks a non-Victory Action in the Supply
//! costing at most four coins; it is set aside for the game under the player's Estate token, and
//! from then on that player's own Estates have its types and abilities. This is not a gain
//! (Dominion-Adventures-Rules p.17).

use crate::card::prelude::*;

pub(crate) struct Inheritance;

impl Behavior for Inheritance {
    const ID: CardId = id::INHERITANCE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const ONCE_PER_GAME: bool = true;
}

fn buy(h: Hook<'_, Inheritance>, buyer: Player) {
    h.plan().ask(Choose { buyer });
}

/// Types and cost as the Supply card has them (G6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    buyer: Player,
}

impl Decide<Inheritance> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let t = s.types_of(card, Whose::Nobody);
        t.has(Types::ACTION) && !t.has(Types::VICTORY) && s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Inheritance>, card: Slot) {
        h.plan().inherit(self.buyer, card);
    }
}

frames!(Inheritance => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { buyer });
