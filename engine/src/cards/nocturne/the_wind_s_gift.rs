//! Two cards, then two cards discarded from hand, or the whole hand when it is smaller.

use crate::card::prelude::*;

pub(crate) struct TheWindsGift;

impl Behavior for TheWindsGift {
    const ID: CardId = id::THE_WINDS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheWindsGift>, p: Player) {
    let mut plan = h.plan();
    plan.draw(p, 2);
    plan.pick(DiscardTwo { owner: p });
}

/// The bound is read when the pick is reached, after the draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    owner: Player,
}

impl Selects<TheWindsGift> for DiscardTwo {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, TheWindsGift>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(TheWindsGift => enum Frame {
    pick DiscardTwo(DiscardTwo),
});
holds!(DiscardTwo { owner });
