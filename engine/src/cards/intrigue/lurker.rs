//! An Action, then one of two: trash an Action of the Supply, or gain an Action from the trash
//! (`docs/rules/cards/intrigue.md`, Lurker). The player of Lurker is the trasher.

use crate::card::prelude::*;

pub(crate) struct Lurker;

impl Behavior for Lurker {
    const ID: CardId = id::LURKER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Lurker>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum Lurk {
        TrashFromSupply,
        GainFromTrash,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Lurker> for Choose {
    type Answer = Lurk;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Lurker>, a: Lurk) {
        let mut p = h.plan();
        match a {
            Lurk::TrashFromSupply => p.ask(FromSupply { owner: self.owner }),
            Lurk::GainFromTrash => p.ask(FromTrash { owner: self.owner }),
        }
    }
}

/// The top card of a Supply pile, if it is an Action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromSupply {
    owner: Player,
}

impl Decide<Lurker> for FromSupply {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION) && s.count(Loc::Supply, card) > 0
    }

    fn resume(self, h: Hook<'_, Lurker>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Supply);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromTrash {
    owner: Player,
}

impl Decide<Lurker> for FromTrash {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Trash)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION)
    }

    fn resume(self, h: Hook<'_, Lurker>, card: Slot) {
        h.plan().gain_from_trash(self.owner, card, GainTo::Discard);
    }
}

frames!(Lurker => enum Frame {
    ask Choose(Choose),
    ask FromSupply(FromSupply),
    ask FromTrash(FromTrash),
});
holds!(Choose { owner });
holds!(FromSupply { owner });
holds!(FromTrash { owner });
