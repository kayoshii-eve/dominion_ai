//! Played: gain a card of 3 to 6 coins from the trash onto the deck, or trash an Action of the hand
//! and gain a card costing up to three more. Either may be chosen though it does nothing
//! (`docs/rules/cards/dark_ages.md`, Graverobber).

use crate::card::prelude::*;

pub(crate) struct Graverobber;

impl Behavior for Graverobber {
    const ID: CardId = id::GRAVEROBBER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Graverobber>, me: Me) {
    h.plan().ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum Rob {
        FromTrash,
        TrashAction,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Graverobber> for Choose {
    type Answer = Rob;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Graverobber>, a: Rob) {
        let mut p = h.plan();
        match a {
            Rob::FromTrash => p.ask(FromTrash { owner: self.owner }),
            Rob::TrashAction => p.ask(TrashOne { owner: self.owner }),
        }
    }
}

/// Of 3 to 6 coins as costs are now; a Potion or Debt puts a cost outside the range.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromTrash {
    owner: Player,
}

impl Decide<Graverobber> for FromTrash {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Trash)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let cost = s.cost_of(card);
        cost.coins >= 3 && cost.le(Cost::coins(6))
    }

    fn resume(self, h: Hook<'_, Graverobber>, card: Slot) {
        h.plan().gain_from_trash(self.owner, card, GainTo::DeckTop);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Graverobber> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION)
    }

    fn resume(self, h: Hook<'_, Graverobber>, card: Slot) {
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpTo { owner: self.owner, this: card });
    }
}

/// The trashed card's cost is read at the gain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    this: Slot,
}

impl Decide<Graverobber> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(s.cost_of(self.this).plus(3))
    }

    fn resume(self, h: Hook<'_, Graverobber>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Graverobber => enum Frame {
    ask Choose(Choose),
    ask FromTrash(FromTrash),
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
});
holds!(Choose { owner });
holds!(FromTrash { owner });
holds!(TrashOne { owner });
holds!(GainUpTo { owner } cards { this });
