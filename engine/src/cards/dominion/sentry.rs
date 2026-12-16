//! A card-defined answer enum (`Fate`), and cards one player has seen and the other has not.
//! Looking leaves the cards on the deck (Dominion2nd p.8): they become known deck-top positions
//! seen by the owner, and the frames hold positions, never the cards.

use crate::card::prelude::*;

pub(crate) struct Sentry;

impl Behavior for Sentry {
    const ID: CardId = id::SENTRY;
    const PLAY: Option<PlayFn> = Some(play);
}

fn play(h: Hook<'_>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner, 1);
    p.add_actions(1);
    p.look_top(me.owner, 2);
    p.ask(FateOf { me, i: 0, back: 0 });
}

modes!(pub(crate) enum Fate { Trash, Discard, Back });
modes!(pub(crate) enum OnTop { First, Second });

/// The fate of the `i`-th looked-at card. `back` counts the cards kept on top so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FateOf {
    me: Me,
    i: u8,
    back: u8,
}

impl Decide for FateOf {
    type Answer = Fate;

    fn subject(&self) -> Player {
        self.me.owner
    }

    fn among(&self, s: &State) {}

    fn resume(self, h: Hook<'_>, a: Fate) {
        let owner = self.me.owner;
        let mut p = h.plan();
        match a {
            Fate::Trash => p.move_top(owner, self.back, Loc::Trash),
            Fate::Discard => p.move_top(owner, self.back, Loc::Discard(owner)),
            Fate::Back => {}
        }
        let back = self.back + u8::from(a == Fate::Back);
        if self.i == 0 {
            p.ask(FateOf { i: 1, back, ..self });
        } else if back == 2 {
            p.ask(Order { me: self.me });
        }
    }
}

/// With two kept: which goes on top. Two of one kind give one choice, which the engine takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Order {
    me: Me,
}

impl Decide for Order {
    type Answer = OnTop;

    fn subject(&self) -> Player {
        self.me.owner
    }

    fn among(&self, s: &State) {}

    fn allows(&self, s: &State, a: OnTop) -> bool {
        todo!("Second only when the two kept cards are different kinds")
    }

    fn resume(self, h: Hook<'_>, a: OnTop) {
        todo!("OnTop::Second: swap the two known top positions")
    }
}

frames!(Sentry => enum Frame {
    ask FateOf(FateOf),
    ask Order(Order),
});
