//! Current wording (Dominion-Rules-DarkAges p.5, with the supplied page on the February 2025
//! errata), in our words: the player names an Action pile in the Supply whose top card is
//! neither a Command nor a Duration card and costs less than this one, and plays that card
//! without moving it. That card is not in play, and an instruction to move it does nothing. This
//! card stays in play for as long as the card it played would have.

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
        eligible(s.types_of(card, Whose::Nobody), s.cost_of(card), s.cost_of(self.me.card()))
    }

    fn resume(self, h: Hook<'_, BandOfMisfits>, card: Slot) {
        h.plan().play_supply(card, self.me);
    }
}

/// An Action that is neither a Command nor a Duration card (the February 2025 errata) and costs
/// less than `this` in every part, so a cost with a Potion or Debt never does (Q-0008).
fn eligible(types: Types, cost: Cost, this: Cost) -> bool {
    types.has(Types::ACTION) && !types.has(Types::COMMAND) && !types.has(Types::DURATION) && cost.lt(this)
}

frames!(BandOfMisfits => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });
