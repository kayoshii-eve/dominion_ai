//! A card costing up to four coins is gained to the hand; a Treasure brings a Villager
//! (Dominion-Renaissance-Rules p.7). What a possessor gains instead brings nothing.

use crate::card::prelude::*;

pub(crate) struct Sculptor;

impl Behavior for Sculptor {
    const ID: CardId = id::SCULPTOR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Sculptor>, me: Me) {
    h.plan().ask(GainToHand { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainToHand {
    owner: Player,
}

impl Decide<Sculptor> for GainToHand {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Sculptor>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand).after(Gained { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    owner: Player,
}

impl After<Sculptor> for Gained {
    fn resume(self, h: Hook<'_, Sculptor>, did: Outcome) {
        let Some(card) = did.card.filter(|_| did.moved > 0) else { return };
        if h.state().types_of(card).has(Types::TREASURE) {
            h.plan().add_villagers(self.owner, 1);
        }
    }
}

frames!(Sculptor => enum Frame {
    ask GainToHand(GainToHand),
    after Gained(Gained),
});
holds!(GainToHand { owner });
holds!(Gained { owner });
