use crate::card::prelude::*;

pub(crate) struct ThroneRoom;

impl Behavior for ThroneRoom {
    const ID: CardId = id::THRONE_ROOM;
    const PLAY: Option<PlayFn> = Some(play);
    const PLAYS_CARDS: bool = true;
}

fn play(h: Hook<'_>, me: Me) {
    h.plan().ask(Choose { me });
}

/// An optional pick of an Action card from hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.me.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card, Whose::Player(self.me.owner)).has(Types::ACTION))
    }

    /// Two plays in a row, the second after the first has resolved completely. The Throne Room
    /// passes itself, so it stays in play as long as the played card does.
    fn resume(self, h: Hook<'_>, a: Option<Slot>) {
        let Some(card) = a else { return };
        h.plan().play(self.me.owner, card, Loc::Hand(self.me.owner), Some(self.me), 2);
    }
}

frames!(ThroneRoom => enum Frame {
    ask Choose(Choose),
});
