//! One more Action; the player picks any number of cards from hand, discards them as one set,
//! then draws as many. Only the number and the top card are shown to the other player
//! (Dominion2nd p.12; Q-0009).

use crate::card::prelude::*;

pub(crate) struct Cellar;

impl Behavior for Cellar {
    const ID: CardId = id::CELLAR;
    const PLAY: Option<PlayFn> = Some(play);
}

fn play(h: Hook<'_>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.pick(Discard { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: held }
    }

    /// The number to draw is the selection's size, known before the discard runs.
    fn take(self, h: Hook<'_>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.draw(self.owner, n);
        spent
    }
}

frames!(Cellar => enum Frame {
    pick Discard(Discard),
});
