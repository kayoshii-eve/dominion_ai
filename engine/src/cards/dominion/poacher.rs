//! One card, one more Action, one coin; then one discard per empty Supply pile, or the whole
//! hand when it is smaller. The draw comes first (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Poacher;

impl Behavior for Poacher {
    const ID: CardId = id::POACHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Poacher>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
    p.pick(DiscardPerEmpty { owner: me.owner() });
}

/// The bound is read when the pick is reached, after the draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardPerEmpty {
    owner: Player,
}

impl Selects<Poacher> for DiscardPerEmpty {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        let n = s.empty_supply_piles().min(held);
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Poacher>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Poacher => enum Frame {
    pick DiscardPerEmpty(DiscardPerEmpty),
});
