//! Played: one card, one more Action, then onto the Tavern mat. At the start of a later turn of
//! its owner it may be called: the engine moves it into play, and the owner trashes a card from
//! hand (Dominion-Adventures-Rules p.5, p.14).

use crate::card::prelude::*;

pub(crate) struct Ratcatcher;

impl Behavior for Ratcatcher {
    const ID: CardId = id::RATCATCHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] = &[Trigger {
        when: When::StartOfTurn,
        live: Live::Tavern,
        optional: true,
        fire: call,
    }];
}

fn play(h: Hook<'_, Ratcatcher>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.to_tavern(me);
}

/// Runs after the engine's call step has put the card into play.
fn call(h: Hook<'_, Ratcatcher>, f: Fired) {
    h.plan().ask(TrashOne { owner: f.player });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Ratcatcher> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Ratcatcher>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Ratcatcher => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });
