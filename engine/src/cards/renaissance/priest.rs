//! Two coins; a card of the hand is trashed; then, for the rest of the turn, two coins for each
//! card its player trashes (Dominion-Renaissance-Rules p.6). The listening starts after this
//! play's own trash and all that trash sets off, also with an empty hand.

use crate::card::prelude::*;

pub(crate) struct Priest;

impl Behavior for Priest {
    const ID: CardId = id::PRIEST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Priest>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.ask(TrashOne { owner: me.owner() });
    p.then(Listen { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Priest> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Priest>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Listen {
    owner: Player,
}

impl Then<Priest> for Listen {
    fn resume(self, h: Hook<'_, Priest>) {
        h.plan().each_time(self.owner, When::Trash, Trashed);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed;

impl Later<Priest> for Trashed {
    fn resume(self, h: Hook<'_, Priest>, _f: Fired) {
        h.plan().add_coins(2);
    }
}

frames!(Priest => enum Frame {
    ask TrashOne(TrashOne),
    then Listen(Listen),
    each Trashed(Trashed),
});
holds!(TrashOne { owner });
holds!(Listen { owner });
holds!(Trashed {});
