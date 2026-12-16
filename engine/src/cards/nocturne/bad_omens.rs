//! The receiver's whole deck goes to the discard pile unseen. Then two Coppers from that pile
//! go onto the deck, named, so both players know them; with fewer than two, the pile is shown
//! to both (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct BadOmens;

impl Behavior for BadOmens {
    const ID: CardId = id::BAD_OMENS;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, BadOmens>, p: Player) {
    let mut plan = h.plan();
    plan.deck_to_discard(p);
    plan.then(Coppers { owner: p });
}

/// Reads the pile after the deck has joined it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Coppers {
    owner: Player,
}

impl Then<BadOmens> for Coppers {
    fn resume(self, h: Hook<'_, BadOmens>) {
        let copper = h.state().slot_of(id::COPPER);
        let held = copper.map_or(0, |c| h.state().count(Loc::Discard(self.owner), c));
        let mut p = h.plan();
        if let Some(copper) = copper {
            for _ in 0..held.min(2) {
                p.discard_to_deck_shown(self.owner, copper);
            }
        }
        if held < 2 {
            p.reveal_discard(self.owner);
        }
    }
}

frames!(BadOmens => enum Frame {
    then Coppers(Coppers),
});
holds!(Coppers { owner });
