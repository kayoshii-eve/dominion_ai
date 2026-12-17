//! Current wording (Dominion-Rules-DarkAges p.5), in our words: the player names an Action pile
//! in the Supply whose card is not a Command card and is cheaper than this one, and follows the
//! instructions of that pile's top card without moving it. That card is not in play, and an
//! instruction to move it does nothing. This card stays in play for as long as the card it
//! followed would have.

use crate::card::prelude::*;

pub(crate) struct BandOfMisfits;

impl Behavior for BandOfMisfits {
    const ID: CardId = id::BAND_OF_MISFITS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for BandOfMisfits {}

fn play(h: Hook<'_, BandOfMisfits>, me: Me) {
    h.plan().ask(Choose { me });
}

/// Required: with no eligible pile the decision has no legal choice and the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<BandOfMisfits> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    /// Types and cost as Supply cards have them: an Inheritance on the owner's Estates does not
    /// make the Estate pile eligible (G6).
    fn allows(&self, s: &State, card: Slot) -> bool {
        let t = s.types_of(card, Whose::Nobody);
        t.has(Types::ACTION) && !t.has(Types::COMMAND) && s.cost_of(card).lt(s.cost_of(self.me.card()))
    }

    fn resume(self, h: Hook<'_, BandOfMisfits>, card: Slot) {
        h.plan().play_supply(card, self.me);
    }
}

frames!(BandOfMisfits => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });
