//! Two coins; the top deck card goes face up to the discard pile, and when that card is an Action the
//! player may play it from there. That play uses no Action, and Vassal does not stay in play
//! for it (Dominion2nd p.14).

use crate::card::prelude::*;

pub(crate) struct Vassal;

impl Behavior for Vassal {
    const ID: CardId = id::VASSAL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Vassal {}

fn play(h: Hook<'_, Vassal>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.discard_from_deck(me.owner(), 0).after(Flipped { owner: me.owner() });
}

/// Receives the discarded card; nothing when the deck and discard pile were both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Flipped {
    owner: Player,
}

impl After<Vassal> for Flipped {
    fn resume(self, h: Hook<'_, Vassal>, did: Outcome) {
        let owner = self.owner;
        let action = did.card.filter(|&c| h.state().types_of(c, Whose::Player(owner)).has(Types::ACTION));
        if let Some(card) = action {
            h.plan().ask(PlayIt { owner, card });
        }
    }
}

/// Picking the card plays it; Stop leaves it in the discard pile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayIt {
    owner: Player,
    card: Slot,
}

impl Decide<Vassal> for PlayIt {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.card)
    }

    fn resume(self, h: Hook<'_, Vassal>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.owner, card, Loc::Discard(self.owner), None, 1);
        }
    }
}

frames!(Vassal => enum Frame {
    after Flipped(Flipped),
    ask PlayIt(PlayIt),
});
