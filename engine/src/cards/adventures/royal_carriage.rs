//! Played: one more Action, then onto the Tavern mat. Right after one of its owner's Actions
//! has resolved without leaving play, it may be called to play that Action again; it then
//! remains in play while the replayed card remains (Dominion-Adventures-Rules p.14-15).

use crate::card::prelude::*;

pub(crate) struct RoyalCarriage;

impl Behavior for RoyalCarriage {
    const ID: CardId = id::ROYAL_CARRIAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::ActionResolved, live: Live::Tavern, optional: true, fire: call }];
}

/// Its hooks play a card.
impl PlaysCards for RoyalCarriage {}

fn play(h: Hook<'_, RoyalCarriage>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.to_tavern(me);
}

/// `f.me` names this copy in play: `turn::fire` called it from the Tavern mat (`call`), which is
/// not a play of it. `f.play` is the resolved Action. The window lists this trigger only while
/// that Action is in play.
fn call(h: Hook<'_, RoyalCarriage>, f: Fired) {
    if let (Some(target), Some(me)) = (f.play, f.me) {
        h.plan().replay(target, me);
    }
}

frames!(RoyalCarriage => enum Frame {});
