//! One card and one more Action now; until the turn ends, the player's first Silver play
//! brings one extra coin. Several Merchants each add a coin to that same first Silver;
//! a later Silver brings nothing (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Merchant;

impl Behavior for Merchant {
    const ID: CardId = id::MERCHANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Merchant>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.this_turn(me.owner(), When::Played, FirstSilver);
}

/// Two Merchants register the same value: one pending entry with a count of two, so the first
/// Silver brings two coins. `f.player` is the Merchant's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FirstSilver;

impl Later<Merchant> for FirstSilver {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.play.is_some_and(|play| {
            play.owner() == f.player && s.id(play.card()) == id::SILVER && s.played_this_turn(play.card()) == 1
        })
    }

    fn resume(self, h: Hook<'_, Merchant>, f: Fired) {
        h.plan().add_coins(1);
    }
}

frames!(Merchant => enum Frame {
    later FirstSilver(FirstSilver),
});
