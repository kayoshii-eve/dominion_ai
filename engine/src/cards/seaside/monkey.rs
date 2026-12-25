//! Until its player's next turn, one card for them each time the other player gains a card; at the
//! start of that turn, one card (`docs/rules/cards/seaside.md`, Monkey).

use crate::card::prelude::*;

pub(crate) struct Monkey;

impl Behavior for Monkey {
    const ID: CardId = id::MONKEY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Monkey>, me: Me) {
    let mut p = h.plan();
    p.watch_others(me, Gained);
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained;

impl Later<Monkey> for Gained {
    fn resume(self, h: Hook<'_, Monkey>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Monkey> for NextTurn {
    fn resume(self, h: Hook<'_, Monkey>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

frames!(Monkey => enum Frame {
    each Gained(Gained),
    later NextTurn(NextTurn),
});
holds!(Gained {});
holds!(NextTurn {});
