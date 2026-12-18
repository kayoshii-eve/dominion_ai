//! An Event a player can buy once per game. The player must pick a Supply Action card that is
//! not a Command or a Duration, costing at most 4 coins and no Potion or Debt; it is set aside
//! for the game under the player's Estate token. From then on, during that player's turns,
//! every Estate is an Action and Command card whose play plays that card (`Estate`,
//! `State::types_of`). Buying it gains nothing (`docs/rules/cards/adventures.md`, Inheritance).

use crate::card::prelude::*;

pub(crate) struct Inheritance;

impl Behavior for Inheritance {
    const ID: CardId = id::INHERITANCE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const ONCE_PER_GAME: bool = true;
}

/// The purchase is marked first: with no card that qualifies the ask ends unanswered, and the
/// player still cannot buy it again and has Estates that are Actions on their turns.
fn buy(h: Hook<'_, Inheritance>, buyer: Player) {
    let mut p = h.plan();
    p.inherit(buyer, None);
    p.ask(Choose { buyer });
}

/// Types and cost as the Supply card has them now (G6): during the buyer's turn the Estates
/// are Commands, so the Estate pile never qualifies.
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
        let t = s.types_of(card);
        let cost = s.cost_of(card);
        let plain = !cost.potion && cost.debt == 0;
        t.has(Types::ACTION) && !t.has(Types::COMMAND) && !t.has(Types::DURATION) && plain && cost.coins <= 4
            && s.in_supply(card)
    }

    fn resume(self, h: Hook<'_, Inheritance>, card: Slot) {
        h.plan().inherit(self.buyer, Some(card));
    }
}

frames!(Inheritance => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { buyer });
