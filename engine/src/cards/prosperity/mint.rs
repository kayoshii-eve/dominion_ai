//! Played: a Treasure of the hand may be revealed for a copy of it from the Supply. Gained, every
//! Treasure in its gainer's play that is no Duration is trashed, all at once
//! (`docs/rules/cards/prosperity.md`, Mint).

use crate::card::prelude::*;

pub(crate) struct Mint;

impl Behavior for Mint {
    const ID: CardId = id::MINT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Mint>, me: Me) {
    h.plan().ask(Show { owner: me.owner() });
}

fn gained(h: Hook<'_, Mint>, f: Fired) {
    h.plan().pick(Treasures { owner: f.player });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Show {
    owner: Player,
}

impl Decide<Mint> for Show {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, Mint>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let offered = h.state().in_supply(card);
        let mut p = h.plan();
        p.reveal(self.owner, card);
        if offered {
            p.gain(self.owner, card, GainTo::Discard);
        }
    }
}

/// A set of all of them, so the trash is one move and every pick is forced.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Treasures {
    owner: Player,
}

impl Selects<Mint> for Treasures {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::InPlay(self.owner), min: u8::MAX, max: u8::MAX }
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let types = s.types_of(card);
        types.has(Types::TREASURE) && !types.has(Types::DURATION)
    }

    fn take(self, h: Hook<'_, Mint>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(Mint => enum Frame {
    ask Show(Show),
    pick Treasures(Treasures),
});
holds!(Show { owner });
holds!(Treasures { owner });
