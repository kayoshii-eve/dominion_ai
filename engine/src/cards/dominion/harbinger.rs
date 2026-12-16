//! One card and one more Action; then the player may move any card from the discard pile to
//! the top of the deck (Dominion2nd p.12). The moved card is shown to the owner only, and a new
//! top of the discard pile is drawn whichever card moved (assumption, Q-0004).

use crate::card::prelude::*;

pub(crate) struct Harbinger;

impl Behavior for Harbinger {
    const ID: CardId = id::HARBINGER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Harbinger>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(FromDiscard { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromDiscard {
    owner: Player,
}

impl Decide<Harbinger> for FromDiscard {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn resume(self, h: Hook<'_, Harbinger>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().discard_to_deck(self.owner, card);
        }
    }
}

frames!(Harbinger => enum Frame {
    ask FromDiscard(FromDiscard),
});
