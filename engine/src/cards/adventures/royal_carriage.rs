//! Played: one more Action, then onto the Tavern mat. Right after one of its owner's Actions
//! has resolved without leaving play, it may be called to play that Action again; it then
//! remains in play while the replayed card remains (Dominion-Adventures-Rules p.14-15).

use crate::card::prelude::*;

pub(crate) struct RoyalCarriage;

impl Behavior for RoyalCarriage {
    const ID: CardId = id::ROYAL_CARRIAGE;
    const PLAY: Option<PlayFn> = Some(play);
    const TRIGGERS: &'static [Trigger] = &[Trigger {
        when: When::ActionResolved,
        live: Live::Tavern,
        optional: true,
        fire: call,
    }];
}

fn play(h: Hook<'_>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.to_tavern(me);
}

/// `f.me` is this card's own play, made by the engine's call step (B2); `f.about` is the
/// resolved Action. The window lists this trigger only while that Action is in play.
fn call(h: Hook<'_>, f: Fired) {
    if let (Some(target), Some(me)) = (f.about, f.me) {
        h.plan().replay(target, me);
    }
}

frames!(RoyalCarriage => enum Frame {});
