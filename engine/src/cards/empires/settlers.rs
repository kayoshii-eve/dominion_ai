//! A card and an Action; then the player looks through the discard pile and may take a Copper from it
//! into the hand, revealed (Dominion-Empires-Rules p.10). The other player is not told whether the
//! pile holds one: that a Copper is kept from it is the player's to say or not, and the engine asks
//! only when there is one, as it does for every choice.

use crate::card::prelude::*;

pub(crate) struct Settlers;

impl Behavior for Settlers {
    const ID: CardId = id::SETTLERS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Settlers>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.look_discard(me.owner());
    p.ask(Find { owner: me.owner() });
}

/// A Copper of the discard pile, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Find {
    owner: Player,
}

impl Decide<Settlers> for Find {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.id(card) == id::COPPER)
    }

    fn resume(self, h: Hook<'_, Settlers>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().discard_to_hand(self.owner, card);
        }
    }
}

frames!(Settlers => enum Frame {
    ask Find(Find),
});
holds!(Find { owner });
