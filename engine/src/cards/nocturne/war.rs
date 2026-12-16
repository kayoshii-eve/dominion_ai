//! Deck cards are turned face up into the open group, one at a time, until one costs exactly
//! three or four coins. That one is trashed and the group discarded. When deck and discard pile
//! run out first, the whole group is discarded and nothing is trashed
//! (Dominion-Nocturne-Rules p.11).

use crate::card::prelude::*;

pub(crate) struct War;

impl Behavior for War {
    const ID: CardId = id::WAR;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, War>, p: Player) {
    h.plan().reveal_top(p, 1).after(Revealed { owner: p });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Revealed {
    owner: Player,
}

impl After<War> for Revealed {
    fn resume(self, h: Hook<'_, War>, did: Outcome) {
        let owner = self.owner;
        let hit = did.card.filter(|&c| {
            let cost = h.state().cost_of(c);
            cost == Cost::coins(3) || cost == Cost::coins(4)
        });
        let mut p = h.plan();
        match (did.card, hit) {
            (Some(_), Some(card)) => {
                p.trash(owner, card, Loc::Aside(owner));
                p.discard_aside(owner);
            }
            (Some(_), None) => p.reveal_top(owner, 1).after(Revealed { owner }),
            (None, _) => {
                p.discard_aside(owner);
            }
        }
    }
}

frames!(War => enum Frame {
    after Revealed(Revealed),
});
holds!(Revealed { owner });
