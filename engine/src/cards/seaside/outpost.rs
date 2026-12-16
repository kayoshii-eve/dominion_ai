//! Works only on the first Outpost play of a turn, and only when the turn before was another
//! player's. Then the Clean-up draws three cards instead of five and the player takes an extra
//! turn after this one; Outpost stays in play until that turn starts (Seaside2nd p.5).

use crate::card::prelude::*;

pub(crate) struct Outpost;

impl Behavior for Outpost {
    const ID: CardId = id::OUTPOST;
    const PLAY: Option<PlayFn> = Some(play);
}

fn play(h: Hook<'_>, me: Me) {
    let s = h.state();
    let works = !s.turn_has(Flag::OutpostPlayed) && !s.previous_turn_was_mine();
    let mut p = h.plan();
    p.set_flag(Flag::OutpostPlayed);
    if works {
        p.cleanup_draw(3);
        p.extra_turn(me.owner(), TurnKind::Outpost);
        p.at_next_turn(me, Stay);
    }
}

/// Holds Outpost in play until the extra turn begins; does nothing itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Stay;

impl Later for Stay {
    fn resume(self, h: Hook<'_>, f: Fired) {}
}

frames!(Outpost => enum Frame {
    later Stay(Stay),
});
