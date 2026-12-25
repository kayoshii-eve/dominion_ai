//! A Way. A coin in place of the played card's own instructions, and for the rest of the turn its
//! player may put a card they gain onto their deck (Dominion-Menagerie-Rules p.14).
//!
//! `may_deck!` is that last effect, which Tracker, Travelling Fair and Tiara have too.

use crate::card::prelude::*;

pub(crate) struct WayOfTheSeal;

impl Behavior for WayOfTheSeal {
    const ID: CardId = id::WAY_OF_THE_SEAL;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheSeal>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.each_time(me.owner(), When::Gain, Gained);
}

modes!(
    pub(crate) enum Onto {
        Leave,
        Deck,
    }
);

/// Declares, for the card `$card`, the pauses `Gained` (the effect registered for each gain) and
/// `Put` (the yes or no of one of them). Each registration asks once for a card that still lies
/// where it was gained (Q-0540): the card list of a card's `frames!` names `each Gained(Gained)`
/// and `ask Put(Put)`.
macro_rules! may_deck {
    ($card:ident) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) struct Gained;

        impl Later<$card> for Gained {
            fn wants(&self, _s: &State, f: &Fired) -> bool {
                f.lies
            }

            fn resume(self, h: Hook<'_, $card>, f: Fired) {
                h.plan().ask(Put { owner: f.player });
            }
        }

        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) struct Put {
            owner: Player,
        }

        impl Decide<$card> for Put {
            type Answer = $crate::cards::menagerie::way_of_the_seal::Onto;

            fn subject(&self) -> Player {
                self.owner
            }

            fn among(&self, _s: &State) {}

            fn resume(self, h: Hook<'_, $card>, a: Self::Answer) {
                if a == $crate::cards::menagerie::way_of_the_seal::Onto::Deck {
                    h.plan().take_moved(TakeTo::DeckTop);
                }
            }
        }

        holds!(Gained {});
        holds!(Put { owner });
    };
}
pub(crate) use may_deck;

may_deck!(WayOfTheSeal);

frames!(WayOfTheSeal => enum Frame {
    each Gained(Gained),
    ask Put(Put),
});
