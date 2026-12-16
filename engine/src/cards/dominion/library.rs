//! Draws one card at a time until the hand holds seven. A drawn Action may be put aside face up
//! instead of kept; the cards put aside go to the discard pile once drawing stops, and a reshuffle in
//! the middle does not take them in (Dominion2nd p.13). With seven or more in hand at the start,
//! nothing is drawn.
//!
//! `Skip` holds the drawn card, which the other player has not seen. It is the owner's own
//! decision, and observation is defined at the viewer's decision (design document F6).

use crate::card::prelude::*;

pub(crate) struct Library;

impl Behavior for Library {
    const ID: CardId = id::LIBRARY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Library>, me: Me) {
    h.plan().then(Next { owner: me.owner() });
}

/// Draws the next card, or ends when the hand is full.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Next {
    owner: Player,
}

impl Then<Library> for Next {
    fn resume(self, h: Hook<'_, Library>) {
        let full = h.hand_size(self.owner) >= 7;
        let mut p = h.plan();
        if full {
            p.discard_aside(self.owner);
        } else {
            p.draw(self.owner, 1).after(Drew { owner: self.owner });
        }
    }
}

/// Receives the card just drawn (B1, B10).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Drew {
    owner: Player,
}

impl After<Library> for Drew {
    fn resume(self, h: Hook<'_, Library>, did: Outcome) {
        let owner = self.owner;
        let action = did.card.filter(|&c| h.state().types_of(c, Whose::Player(owner)).has(Types::ACTION));
        let mut p = h.plan();
        match (did.card, action) {
            (None, _) => {
                p.discard_aside(owner);
            }
            (Some(_), Some(card)) => p.ask(Skip { owner, card }),
            (Some(_), None) => p.then(Next { owner }),
        }
    }
}

/// Picking the card puts it aside; Stop keeps it in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Skip {
    owner: Player,
    card: Slot,
}

impl Decide<Library> for Skip {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.card)
    }

    fn resume(self, h: Hook<'_, Library>, a: Option<Slot>) {
        let mut p = h.plan();
        if let Some(card) = a {
            p.set_aside(self.owner, card);
        }
        p.then(Next { owner: self.owner });
    }
}

frames!(Library => enum Frame {
    then Next(Next),
    after Drew(Drew),
    ask Skip(Skip),
});
