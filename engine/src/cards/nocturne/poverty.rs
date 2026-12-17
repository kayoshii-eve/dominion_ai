//! A hand above three cards is cut back to three by discarding, as Militia's victims do.

use crate::card::prelude::*;

pub(crate) struct Poverty;

impl Behavior for Poverty {
    const ID: CardId = id::POVERTY;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Poverty>, p: Player) {
    let n = h.hand_size(p);
    if n > 3 {
        let excess = (n - 3).min(u8::MAX as u16) as u8;
        h.plan().pick(DiscardDown { owner: p, excess });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    owner: Player,
    excess: u8,
}

impl Selects<Poverty> for DiscardDown {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, Poverty>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Poverty => enum Frame {
    pick DiscardDown(DiscardDown),
});
holds!(DiscardDown { owner, excess });
