//! The player trashes a card from hand and gains a card costing at most two coins more. With
//! an empty hand nothing happens (Dominion2nd p.14).

use crate::card::prelude::*;

pub(crate) struct Remodel;

impl Behavior for Remodel {
    const ID: CardId = id::REMODEL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Remodel>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Remodel> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Remodel>, card: Slot) {
        let cap = h.state().cost_of(card).plus(2);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpTo { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    cap: Cost,
}

impl Decide<Remodel> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Remodel>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Remodel => enum Frame {
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
});
