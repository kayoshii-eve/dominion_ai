//! A receiver holding at least five cards discards one Action or Treasure; holding neither
//! kind, they show the hand instead (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Fear;

impl Behavior for Fear {
    const ID: CardId = id::FEAR;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Fear>, p: Player) {
    let s = h.state();
    if h.hand_size(p) < 5 {
        return;
    }
    let any = s.any(Loc::Hand(p), &|c| s.types_of(c, Whose::Player(p)).has(Types::ACTION.with(Types::TREASURE)));
    let mut plan = h.plan();
    if any {
        plan.ask(DiscardOne { owner: p });
    } else {
        plan.reveal_hand(p);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOne {
    owner: Player,
}

impl Decide<Fear> for DiscardOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Slot) -> bool {
        s.types_of(a, Whose::Player(self.owner)).has(Types::ACTION.with(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, Fear>, a: Slot) {
        h.plan().discard(self.owner, a, Loc::Hand(self.owner));
    }
}

frames!(Fear => enum Frame {
    ask DiscardOne(DiscardOne),
});
holds!(DiscardOne { owner });
