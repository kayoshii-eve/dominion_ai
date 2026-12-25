//! An Event: its buyer trashes three cards from hand at once, then the other player, holding five
//! or more, trashes one of their choice (`docs/rules/cards/plunder.md`, Maelstrom). No Attack.

use crate::card::prelude::*;

pub(crate) struct Maelstrom;

impl Behavior for Maelstrom {
    const ID: CardId = id::MAELSTROM;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

const TRASHED: u8 = 3;
const HOLDING: u16 = 5;

fn buy(h: Hook<'_, Maelstrom>, buyer: Player) {
    let mut p = h.plan();
    p.pick(Three { buyer });
    p.then(Others { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Three {
    buyer: Player,
}

impl Selects<Maelstrom> for Three {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.buyer)).min(TRASHED.into()) as u8;
        SetSpec { from: Loc::Hand(self.buyer), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Maelstrom>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

/// The other player's hand, as it is after the buyer's trash and all it set off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Others {
    buyer: Player,
}

impl Then<Maelstrom> for Others {
    fn resume(self, h: Hook<'_, Maelstrom>) {
        let owner = self.buyer.other();
        if h.hand_size(owner) >= HOLDING {
            h.plan().ask(One { owner });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct One {
    owner: Player,
}

impl Decide<Maelstrom> for One {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Maelstrom>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Maelstrom => enum Frame {
    pick Three(Three),
    then Others(Others),
    ask One(One),
});
holds!(Three { buyer });
holds!(Others { buyer });
holds!(One { owner });
