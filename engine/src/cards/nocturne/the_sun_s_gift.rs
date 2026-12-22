//! The receiver looks at the top four deck cards, discards any of them at once, and puts the
//! others back in an order of their choosing. A shorter deck is topped up by a shuffle first,
//! and with fewer cards in all, the effect uses those there are (Dominion2nd p.8).

use crate::card::prelude::*;

pub(crate) struct TheSunsGift;

impl Behavior for TheSunsGift {
    const ID: CardId = id::THE_SUNS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheSunsGift>, p: Player) {
    let mut plan = h.plan();
    plan.look_top(p, 4);
    plan.pick(DiscardLooked { owner: p });
}

/// A set of the looked-at cards to discard together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardLooked {
    owner: Player,
}

impl Selects<TheSunsGift> for DiscardLooked {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let looked = s.size(Loc::DeckTop(self.owner, 4)) as u8;
        SetSpec { from: Loc::DeckTop(self.owner, 4), min: 0, max: looked }
    }

    fn take(self, h: Hook<'_, TheSunsGift>, sel: Selection) -> Spent {
        let looked = h.state().size(Loc::DeckTop(self.owner, 4)) as u8;
        let kept = looked.saturating_sub(sel.len());
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.then(Arrange { owner: self.owner, at: 0, kept });
        spent
    }
}

/// Fixes the kept cards from the top down: position `at` next, among positions `at..kept`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Arrange {
    owner: Player,
    at: u8,
    kept: u8,
}

impl Then<TheSunsGift> for Arrange {
    fn resume(self, h: Hook<'_, TheSunsGift>) {
        if self.at + 1 < self.kept {
            h.plan().ask(Place { owner: self.owner, at: self.at, kept: self.kept });
        }
    }
}

/// Which kind goes at position `at`. One kind left gives one choice, which the engine takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    owner: Player,
    at: u8,
    kept: u8,
}

impl Decide<TheSunsGift> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, self.kept))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        (self.at..self.kept).any(|i| s.known_top(self.owner, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, TheSunsGift>, card: Slot) {
        let mut p = h.plan();
        p.place_known(self.owner, card, self.at, self.kept);
        p.then(Arrange { owner: self.owner, at: self.at + 1, kept: self.kept });
    }
}

frames!(TheSunsGift => enum Frame {
    pick DiscardLooked(DiscardLooked),
    then Arrange(Arrange),
    ask Place(Place),
});
holds!(DiscardLooked { owner });
holds!(Arrange { owner, at, kept });
holds!(Place { owner, at, kept });
