//! The receiver searches their discard pile and may move one card from it to the top of the
//! deck, seen by the owner only. With an empty pile nothing happens (Dominion-Nocturne-Rules
//! p.11). What the other player sees of the pile's top is as for Harbinger (Q-0004). The look is a
//! step, as Harbinger's is: in a possessed turn the possessor sees the pile it chooses from
//! (Dominion-Alchemy-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct TheMoonsGift;

impl Behavior for TheMoonsGift {
    const ID: CardId = id::THE_MOONS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheMoonsGift>, p: Player) {
    let mut plan = h.plan();
    plan.look_discard(p);
    plan.ask(FromDiscard { owner: p });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromDiscard {
    owner: Player,
}

impl Decide<TheMoonsGift> for FromDiscard {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn resume(self, h: Hook<'_, TheMoonsGift>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().discard_to_deck(self.owner, card);
        }
    }
}

frames!(TheMoonsGift => enum Frame {
    ask FromDiscard(FromDiscard),
});
holds!(FromDiscard { owner });
