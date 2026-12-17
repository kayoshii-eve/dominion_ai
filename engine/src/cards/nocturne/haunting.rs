//! A receiver holding at least four cards puts one of them on the deck, seen by the owner
//! only.

use crate::card::prelude::*;

pub(crate) struct Haunting;

impl Behavior for Haunting {
    const ID: CardId = id::HAUNTING;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Haunting>, p: Player) {
    if h.hand_size(p) >= 4 {
        h.plan().ask(PutBack { owner: p });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    owner: Player,
}

impl Decide<Haunting> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Haunting>, a: Slot) {
        h.plan().topdeck(self.owner, a);
    }
}

frames!(Haunting => enum Frame {
    ask PutBack(PutBack),
});
holds!(PutBack { owner });
