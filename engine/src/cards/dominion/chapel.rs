//! The player trashes between zero and four cards from hand, picked as one set.

use crate::card::prelude::*;

pub(crate) struct Chapel;

impl Behavior for Chapel {
    const ID: CardId = id::CHAPEL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Chapel>, me: Me) {
    h.plan().pick(Trash { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    owner: Player,
}

impl Selects<Chapel> for Trash {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: 4 }
    }

    fn take(self, h: Hook<'_, Chapel>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(Chapel => enum Frame {
    pick Trash(Trash),
});
