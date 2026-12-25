//! At the start of each of its player's later turns, one card, for the rest of the game: it stays in
//! play (`docs/rules/cards/adventures.md`, Hireling).

use crate::card::prelude::*;

pub(crate) struct Hireling;

impl Behavior for Hireling {
    const ID: CardId = id::HIRELING;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Hireling>, me: Me) {
    h.plan().each_turn(me, Start);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Start;

impl Later<Hireling> for Start {
    fn resume(self, h: Hook<'_, Hireling>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

frames!(Hireling => enum Frame {
    each Start(Start),
});
holds!(Start {});
