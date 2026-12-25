//! With Debt, three coins. Without, a card of the hand is trashed, a card costing more coins is
//! gained, and the difference in coins is taken as Debt
//! (`docs/rules/cards/rising_sun.md`, Change). Which of the two is read when it resolves, so Debt
//! may be paid first. Only coins are compared; both costs are read when the card is chosen.

use crate::card::prelude::*;
use crate::turn::Act;

pub(crate) struct Change;

impl Behavior for Change {
    const ID: CardId = id::CHANGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Change>, me: Me) {
    let mut p = h.plan();
    p.may_act(Act::PayDebtFromCoffers);
    p.then(Resolve { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Resolve {
    owner: Player,
}

impl Then<Change> for Resolve {
    fn resume(self, h: Hook<'_, Change>) {
        let indebted = h.state().debt(self.owner) > 0;
        let held = h.hand_size(self.owner) > 0;
        let mut p = h.plan();
        if indebted {
            p.add_coins(3);
        } else if held {
            p.ask(TrashOne { owner: self.owner });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Change> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Change>, card: Slot) {
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainDearer { owner: self.owner, trashed: card });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainDearer {
    owner: Player,
    trashed: Slot,
}

impl Decide<Change> for GainDearer {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).coins > s.cost_of(self.trashed).coins
    }

    fn resume(self, h: Hook<'_, Change>, card: Slot) {
        let debt = h.state().cost_of(card).coins - h.state().cost_of(self.trashed).coins;
        let mut p = h.plan();
        p.gain(self.owner, card, GainTo::Discard);
        p.take_debt(debt);
    }
}

frames!(Change => enum Frame {
    then Resolve(Resolve),
    ask TrashOne(TrashOne),
    ask GainDearer(GainDearer),
});
holds!(Resolve { owner });
holds!(TrashOne { owner });
holds!(GainDearer { owner } cards { trashed });
