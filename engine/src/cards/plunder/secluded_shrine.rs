//! One coin. The next time its player gains a Treasure, in any turn, they may trash up to two cards
//! from their hand (`docs/rules/cards/plunder.md`, Secluded Shrine).

use crate::card::prelude::*;

pub(crate) struct SecludedShrine;

impl Behavior for SecludedShrine {
    const ID: CardId = id::SECLUDED_SHRINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SecludedShrine>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.next_time(me, When::Gain, Gained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained;

impl Later<SecludedShrine> for Gained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|k| s.types_of(k).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, SecludedShrine>, f: Fired) {
        h.plan().pick(Trash { owner: f.player });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    owner: Player,
}

impl Selects<SecludedShrine> for Trash {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: 2 }
    }

    fn take(self, h: Hook<'_, SecludedShrine>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(SecludedShrine => enum Frame {
    later Gained(Gained),
    pick Trash(Trash),
});
holds!(Gained {});
holds!(Trash { owner });
