//! The player gains a Supply card whose cost is at most four coins (Dominion2nd p.14).

use crate::card::prelude::*;

pub(crate) struct Workshop;

impl Behavior for Workshop {
    const ID: CardId = id::WORKSHOP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Workshop>, me: Me) {
    h.plan().ask(GainUpTo { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<Workshop> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Workshop>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Workshop => enum Frame {
    ask GainUpTo(GainUpTo),
});
