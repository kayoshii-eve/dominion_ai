//! A Project: each time its owner trashes a card in another way, on any turn, they may trash a card
//! from their hand (Dominion-Renaissance-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct Sewers;

impl Behavior for Sewers {
    const ID: CardId = id::SEWERS;
    const WANTS: Option<WantsFn> = Some(wants);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Owned, optional: true, fire }];
}

/// With no card in hand there is nothing to choose, so nothing is asked. The hand is read each
/// time the window lists its sources: a card another effect of the same trash brings counts.
fn wants(s: &State, f: &Fired) -> bool {
    s.size(Loc::Hand(f.player)) > 0
}

fn fire(h: Hook<'_, Sewers>, f: Fired) {
    h.plan().ask(TrashOne { owner: f.player });
}

/// Required: the choice of the source in the window was the "may".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Sewers> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Sewers>, card: Slot) {
        let sewers = h.state().landscape_index(id::SEWERS);
        h.plan().trash_unheard(self.owner, card, Loc::Hand(self.owner), sewers);
    }
}

frames!(Sewers => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });
