//! The receiver may trash one card from hand.

use crate::card::prelude::*;

pub(crate) struct TheFlamesGift;

impl Behavior for TheFlamesGift {
    const ID: CardId = id::THE_FLAMES_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheFlamesGift>, p: Player) {
    h.plan().ask(TrashOne { owner: p });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<TheFlamesGift> for TrashOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, TheFlamesGift>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().trash(self.owner, card, Loc::Hand(self.owner));
        }
    }
}

frames!(TheFlamesGift => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });
