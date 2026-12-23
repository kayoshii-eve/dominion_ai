//! Two points at the end. When its player discards it, save in Clean-up, it may be shown for a Gold
//! (Hinterlands-2022 p.6).

use crate::card::prelude::*;

pub(crate) struct Tunnel;

impl Behavior for Tunnel {
    const ID: CardId = id::TUNNEL;
    const SCORE: Option<ScoreFn> = Some(|_, _| 2);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Discard, live: Live::Moved, optional: true, fire: discarded }];
}

/// It may be shown with no Gold left, for nothing.
fn discarded(h: Hook<'_, Tunnel>, f: Fired) {
    let gold = h.state().slot_of(id::GOLD);
    let mut p = h.plan();
    p.reveal_moved();
    if let Some(gold) = gold {
        p.gain(f.player, gold, GainTo::Discard);
    }
}

frames!(Tunnel => enum Frame {});
