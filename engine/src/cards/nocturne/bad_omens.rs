//! The receiver's whole deck goes to the discard pile unseen. Then two Coppers from that pile
//! go onto the deck, named, so both players know them; with fewer than two, the pile is shown
//! to both (Dominion-Nocturne-Rules p.10). The two are one act, done while the owner looks through
//! the pile: the card that lies on top between them is shown to nobody. A top that is no Copper, or
//! that has another Copper to take its place, stays (Q-0004).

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
            p.discard_to_deck_shown(self.owner, copper, held.min(2));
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
