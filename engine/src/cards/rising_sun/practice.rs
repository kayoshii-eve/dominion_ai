//! An Event: an Action card from the hand may be played twice
//! (`docs/rules/cards/rising_sun.md`, Practice). The plays are in the Buy phase, use no Action and
//! no card stays in play for them.

use crate::card::prelude::*;

pub(crate) struct Practice;

impl Behavior for Practice {
    const ID: CardId = id::PRACTICE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// Its hooks play a card.
impl PlaysCards for Practice {}

fn buy(h: Hook<'_, Practice>, buyer: Player) {
    h.plan().ask(PlayTwice { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayTwice {
    buyer: Player,
}

impl Decide<Practice> for PlayTwice {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.buyer)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION) && !s.barred(self.buyer, c))
    }

    fn resume(self, h: Hook<'_, Practice>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.buyer, card, Loc::Hand(self.buyer), None, 2);
        }
    }
}

frames!(Practice => enum Frame {
    ask PlayTwice(PlayTwice),
});
holds!(PlayTwice { buyer });
