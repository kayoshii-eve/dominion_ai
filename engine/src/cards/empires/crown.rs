//! In its owner's Action phase it plays an Action card of the hand twice, in their Buy phase a
//! Treasure. The phase decides, and not how the Crown was played (EM p.8); outside both it does
//! nothing.

use crate::card::prelude::*;

pub(crate) struct Crown;

impl Behavior for Crown {
    const ID: CardId = id::CROWN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for Crown {}

/// The type of the cards a Crown of `p` plays now.
fn plays(s: &State, p: Player) -> Option<Types> {
    match s.phase() {
        _ if s.turn_player() != p => None,
        Phase::Action => Some(Types::ACTION),
        Phase::Treasure | Phase::Buy => Some(Types::TREASURE),
        Phase::Start | Phase::Night | Phase::Cleanup => None,
    }
}

fn play(h: Hook<'_, Crown>, me: Me) {
    if plays(h.state(), me.owner()).is_some() {
        h.plan().ask(Choose { me });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Crown> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        let of = plays(s, self.me.owner());
        a.is_none_or(|card| of.is_some_and(|t| s.types_of(card).has(t)))
    }

    fn resume(self, h: Hook<'_, Crown>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2);
    }
}

frames!(Crown => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });
