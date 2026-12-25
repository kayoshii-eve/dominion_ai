//! An Event: pay any number of coins more and trash that many cards from hand
//! (`docs/rules/cards/rising_sun.md`, Asceticism). The number comes first, one coin more a
//! decision, up to the smaller of the coins and the hand; it is paid as one amount, then that many
//! cards are picked and trashed at once. The -1 coin token has no part in paying.

use crate::card::prelude::*;

pub(crate) struct Asceticism;

impl Behavior for Asceticism {
    const ID: CardId = id::ASCETICISM;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Asceticism>, buyer: Player) {
    h.plan().ask(OneMore { buyer, paid: 0 });
}

modes!(
    pub(crate) enum Accept {
        More,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct OneMore {
    buyer: Player,
    paid: u8,
}

impl Decide<Asceticism> for OneMore {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<Accept>) -> bool {
        let paid = u16::from(self.paid);
        a.is_none() || (self.paid < u8::MAX && paid < s.turn_coins() && paid < s.size(Loc::Hand(self.buyer)))
    }

    fn resume(self, h: Hook<'_, Asceticism>, a: Option<Accept>) {
        let OneMore { buyer, paid } = self;
        let mut p = h.plan();
        if a.is_some() {
            p.ask(OneMore { buyer, paid: paid + 1 });
        } else if paid > 0 {
            p.pay_coins(paid);
            p.pick(Trash { buyer, n: paid });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    buyer: Player,
    n: u8,
}

impl Selects<Asceticism> for Trash {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.buyer), min: self.n, max: self.n }
    }

    fn take(self, h: Hook<'_, Asceticism>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(Asceticism => enum Frame {
    ask OneMore(OneMore),
    pick Trash(Trash),
});
holds!(OneMore { buyer, paid });
holds!(Trash { buyer, n });
