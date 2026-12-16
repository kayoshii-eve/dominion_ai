//! Current wording (Dominion-Rules-DarkAges p.5): plays a non-Command Action card from the
//! Supply that costs less than this. The played card stays in the Supply and is not in play;
//! "this" in its instructions is that Supply card, which cannot be moved. Band of Misfits stays
//! in play as long as the card it played would have.

use crate::card::prelude::*;

pub(crate) struct BandOfMisfits;

impl Behavior for BandOfMisfits {
    const ID: CardId = id::BAND_OF_MISFITS;
    const PLAY: Option<PlayFn> = Some(play);
    const PLAYS_CARDS: bool = true;
}

fn play(h: Hook<'_>, me: Me) {
    h.plan().ask(Choose { me });
}

/// Required: with no eligible pile the decision has no legal choice and the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::supply()
    }

    /// Types and cost as Supply cards have them: an Inheritance on the owner's Estates does not
    /// make the Estate pile eligible (G6).
    fn allows(&self, s: &State, card: Slot) -> bool {
        let t = s.types_of(card, Whose::Nobody);
        t.has(Types::ACTION) && !t.has(Types::COMMAND) && s.cost_of(card).lt(s.cost_of(self.me.card))
    }

    fn resume(self, h: Hook<'_>, card: Slot) {
        h.plan().play_supply(card, self.me);
    }
}

frames!(BandOfMisfits => enum Frame {
    ask Choose(Choose),
});
