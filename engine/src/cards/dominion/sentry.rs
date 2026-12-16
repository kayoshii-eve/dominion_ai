//! A card-defined answer enum (`Fate`), and cards one player has seen and the other has not.
//! Looking leaves the cards on the deck (Dominion2nd p.8): they become known deck positions
//! seen by the owner, and the frames hold positions, never the cards.

use crate::card::prelude::*;

pub(crate) struct Sentry;

impl Behavior for Sentry {
    const ID: CardId = id::SENTRY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Sentry>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.look_top(me.owner(), 2);
    p.ask(FateOf { me, i: 0, back: 0 });
}

modes!(pub(crate) enum Fate { Trash, Discard, Back });
modes!(pub(crate) enum OnTop { First, Second });

/// The fate of the `i`-th looked-at card. `back` counts the cards kept on top so far, which is
/// also the deck position of the card being decided. Offered only while a looked-at card is
/// there: with fewer than two cards in deck and discard pile together, the second decision has
/// no legal choice and ends (Dominion2nd p.8, p.14).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FateOf {
    me: Me,
    i: u8,
    back: u8,
}

impl Decide<Sentry> for FateOf {
    type Answer = Fate;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, s: &State) {}

    fn allows(&self, s: &State, a: Fate) -> bool {
        s.known_top(self.me.owner(), self.back).is_some()
    }

    fn resume(self, h: Hook<'_, Sentry>, a: Fate) {
        let owner = self.me.owner();
        let mut p = h.plan();
        match a {
            Fate::Trash => {
                p.trash_from_deck(owner, self.back);
            }
            Fate::Discard => {
                p.discard_from_deck(owner, self.back);
            }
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
/// `Second` moves the lower card up to the top (`place_known`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Order {
    me: Me,
}

impl Decide<Sentry> for Order {
    type Answer = OnTop;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, s: &State) {}

    fn allows(&self, s: &State, a: OnTop) -> bool {
        let owner = self.me.owner();
        a == OnTop::First || s.known_top(owner, 0) != s.known_top(owner, 1)
    }

    fn resume(self, h: Hook<'_, Sentry>, a: OnTop) {
        let owner = self.me.owner();
        let second = h.state().known_top(owner, 1);
        if let (OnTop::Second, Some(card)) = (a, second) {
            h.plan().place_known(owner, card, 0);
        }
    }
}

frames!(Sentry => enum Frame {
    ask FateOf(FateOf),
    ask Order(Order),
});
