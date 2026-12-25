//! A Buy; for the rest of the turn its player may put a card they gain onto their deck; and they
//! may play a Treasure from hand twice (Prosperity-2022 p.6).

use crate::card::prelude::*;
use crate::cards::menagerie::way_of_the_seal::may_deck;

pub(crate) struct Tiara;

impl Behavior for Tiara {
    const ID: CardId = id::TIARA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// It asks which Treasure to play.
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for Tiara {}

fn play(h: Hook<'_, Tiara>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.each_time(me.owner(), When::Gain, Gained);
    p.ask(Choose { me });
}

/// An optional pick of a Treasure from hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Tiara> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::TREASURE) && !s.barred(self.me.owner(), card))
    }

    /// Two plays in a row. The Tiara passes itself, so it leaves play no earlier than the
    /// Treasure.
    fn resume(self, h: Hook<'_, Tiara>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2);
    }
}

may_deck!(Tiara);

frames!(Tiara => enum Frame {
    each Gained(Gained),
    ask Put(Put),
    ask Choose(Choose),
});
holds!(Choose { me });
