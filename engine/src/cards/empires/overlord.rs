//! As the Empires rulebook in sources has it (Q-0007): the player picks an Action card on top of
//! a Supply pile costing at most five coins, and this card takes on that card's identity while
//! in play, following its instructions. A later play of the same Overlord, through Throne Room,
//! follows the card picked the first time without asking again (Dominion-Empires-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Overlord;

impl Behavior for Overlord {
    const ID: CardId = id::OVERLORD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Overlord {}

fn play(h: Hook<'_, Overlord>, me: Me) {
    h.plan().ask(Choose { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Overlord> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card, Whose::Nobody).has(Types::ACTION) && s.cost_of(card).le(Cost::coins(5))
    }

    fn resume(self, h: Hook<'_, Overlord>, card: Slot) {
        h.plan().become_card(self.me, card);
    }
}

frames!(Overlord => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });
