//! Optionally a Copper in hand goes to the trash; only then three coins (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Moneylender;

impl Behavior for Moneylender {
    const ID: CardId = id::MONEYLENDER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Moneylender>, me: Me) {
    h.plan().ask(TrashCopper { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashCopper {
    owner: Player,
}

impl Decide<Moneylender> for TrashCopper {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.id(c) == id::COPPER)
    }

    /// The Copper was picked from hand just now, so the trash cannot miss.
    fn resume(self, h: Hook<'_, Moneylender>, a: Option<Slot>) {
        let Some(copper) = a else { return };
        let mut p = h.plan();
        p.trash(self.owner, copper, Loc::Hand(self.owner));
        p.add_coins(3);
    }
}

frames!(Moneylender => enum Frame {
    ask TrashCopper(TrashCopper),
});
