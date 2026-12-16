//! One card and one more Action now; for the rest of the turn, the first Silver the player
//! plays brings one extra coin. Several Merchants each add a coin to that same first Silver;
//! a later Silver brings nothing (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Merchant;

impl Behavior for Merchant {
    const ID: CardId = id::MERCHANT;
    const PLAY: Option<PlayFn> = Some(play);
}

fn play(h: Hook<'_>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.this_turn(me.owner(), When::Played, FirstSilver { owner: me.owner() });
}

/// Two Merchants register the same value: one pending entry with a count of two, so the first
/// Silver brings two coins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FirstSilver {
    owner: Player,
}

impl Later for FirstSilver {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.about.is_some_and(|play| {
            play.owner() == self.owner && s.id(play.card()) == id::SILVER && s.played_this_turn(play.card()) == 1
        })
    }

    fn resume(self, h: Hook<'_>, f: Fired) {
        h.plan().add_coins(1);
    }
}

frames!(Merchant => enum Frame {
    later FirstSilver(FirstSilver),
});
