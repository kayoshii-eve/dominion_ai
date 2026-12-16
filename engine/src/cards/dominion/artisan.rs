//! The player gains into hand a card costing at most five coins, then puts any card from hand
//! on top of the deck, possibly the one just gained (Dominion2nd p.12).

use crate::card::prelude::*;

pub(crate) struct Artisan;

impl Behavior for Artisan {
    const ID: CardId = id::ARTISAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Artisan>, me: Me) {
    let mut p = h.plan();
    p.ask(GainToHand { owner: me.owner() });
    p.ask(PutBack { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainToHand {
    owner: Player,
}

impl Decide<Artisan> for GainToHand {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(5))
    }

    fn resume(self, h: Hook<'_, Artisan>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

/// Not shown: the deck position is known to the owner only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    owner: Player,
}

impl Decide<Artisan> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Artisan>, card: Slot) {
        h.plan().topdeck(self.owner, card);
    }
}

frames!(Artisan => enum Frame {
    ask GainToHand(GainToHand),
    ask PutBack(PutBack),
});
