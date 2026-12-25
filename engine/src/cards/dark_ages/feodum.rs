//! At game end, a point for every three Silvers its owner has, rounded down. Trashed, it gains its
//! trasher three Silvers (`docs/rules/cards/dark_ages.md`, Feodum).

use crate::card::prelude::*;

pub(crate) struct Feodum;

impl Behavior for Feodum {
    const ID: CardId = id::FEODUM;
    const SCORE: Option<ScoreFn> = Some(score);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn score(s: &State, p: Player) -> i16 {
    s.slot_of(id::SILVER).map_or(0, |silver| (s.owned_of(p, silver) / 3) as i16)
}

fn trashed(h: Hook<'_, Feodum>, f: Fired) {
    let Some(silver) = h.state().slot_of(id::SILVER) else { return };
    let mut p = h.plan();
    for _ in 0..3 {
        p.gain(f.player, silver, GainTo::Discard);
    }
}

frames!(Feodum => enum Frame {});
