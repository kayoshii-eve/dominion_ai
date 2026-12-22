//! Played: four cards. Trashed itself, it gains its trasher a Duchy or three Estates, at the
//! trasher's choice, an empty pile included (Dominion-Rules-DarkAges p.7).

use crate::card::prelude::*;

pub(crate) struct HuntingGrounds;

impl Behavior for HuntingGrounds {
    const ID: CardId = id::HUNTING_GROUNDS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn play(h: Hook<'_, HuntingGrounds>, me: Me) {
    h.plan().draw(me.owner(), 4);
}

fn trashed(h: Hook<'_, HuntingGrounds>, f: Fired) {
    h.plan().ask(Choose { owner: f.player });
}

modes!(
    pub(crate) enum Land {
        Duchy,
        Estates,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<HuntingGrounds> for Choose {
    type Answer = Land;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, HuntingGrounds>, a: Land) {
        let (card, n) = match a {
            Land::Duchy => (id::DUCHY, 1),
            Land::Estates => (id::ESTATE, 3),
        };
        let Some(card) = h.state().slot_of(card) else { return };
        let mut p = h.plan();
        for _ in 0..n {
            p.gain(self.owner, card, GainTo::Discard);
        }
    }
}

frames!(HuntingGrounds => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });
