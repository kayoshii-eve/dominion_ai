//! Three cards; at the start of its player's next turn it goes from play onto their deck
//! (DomPlunder p.4).

use crate::card::prelude::*;

pub(crate) struct Crew;

impl Behavior for Crew {
    const ID: CardId = id::CREW;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Crew>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.at_next_turn(me, NextTurn);
}

/// Played twice by a Throne Room it goes once: the second copy finds no card in play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Crew> for NextTurn {
    fn wants(&self, _s: &State, f: &Fired) -> bool {
        f.me.is_some()
    }

    fn resume(self, h: Hook<'_, Crew>, f: Fired) {
        if let Some(me) = f.me {
            h.plan().to_deck(me);
        }
    }
}

frames!(Crew => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});
