//! Two cards; then a card of the hand is trashed, and each coin of its cost is a Villager
//! (Dominion-Renaissance-Rules p.6). The cost is read as the card is trashed; Potion and Debt
//! count for nothing.

use crate::card::prelude::*;

pub(crate) struct Recruiter;

impl Behavior for Recruiter {
    const ID: CardId = id::RECRUITER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Recruiter>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.ask(TrashOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Recruiter> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Recruiter>, card: Slot) {
        let coins = h.state().cost_of(card).coins;
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        if coins > 0 {
            p.add_villagers(self.owner, coins);
        }
    }
}

frames!(Recruiter => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });
