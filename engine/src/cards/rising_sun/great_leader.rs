//! A Prophecy: once it has come true, each play of an Action card gives an Action after it is
//! resolved, the play of the Omen that took the last Sun too (RisingSun-2024 p.8, Q-0225).

use crate::card::prelude::*;

pub(crate) struct GreatLeader;

impl Behavior for GreatLeader {
    const ID: CardId = id::GREAT_LEADER;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::ActionResolved, live: Live::Table, optional: false, fire }];
    const WANTS: Option<WantsFn> = Some(wants);
}

/// An Action still in play or not, one that a card played where it lies too.
fn wants(s: &State, f: &Fired) -> bool {
    f.play.is_some_and(|p| s.types_of(p.card()).has(Types::ACTION))
}

fn fire(h: Hook<'_, GreatLeader>, _f: Fired) {
    h.plan().add_actions(1);
}

frames!(GreatLeader => enum Frame {});
