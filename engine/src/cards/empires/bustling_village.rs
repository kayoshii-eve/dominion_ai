//! A card and three Actions; then the player looks through the discard pile and may take a Settlers
//! from it into the hand, revealed (Dominion-Empires-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct BustlingVillage;

impl Behavior for BustlingVillage {
    const ID: CardId = id::BUSTLING_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, BustlingVillage>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(3);
    p.look_discard(me.owner());
    p.ask(Find { owner: me.owner() });
}

/// A Settlers of the discard pile, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Find {
    owner: Player,
}

impl Decide<BustlingVillage> for Find {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.id(card) == id::SETTLERS)
    }

    fn resume(self, h: Hook<'_, BustlingVillage>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().discard_to_hand(self.owner, card);
        }
    }
}

frames!(BustlingVillage => enum Frame {
    ask Find(Find),
});
holds!(Find { owner });
