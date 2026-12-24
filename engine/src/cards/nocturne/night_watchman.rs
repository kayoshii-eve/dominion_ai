//! A look at the top five: any are discarded together and the rest go back in the player's order
//! (Dominion-Nocturne-Rules p.7). A shorter deck is topped up by a shuffle, and with fewer cards
//! in all the effect uses those there are. It is gained to the hand. What is discarded is known by
//! its number and the top card (Q-0009).

use crate::card::prelude::*;

pub(crate) struct NightWatchman;

impl Behavior for NightWatchman {
    const ID: CardId = id::NIGHT_WATCHMAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GAINED_TO: GainTo = GainTo::Hand;
}

fn play(h: Hook<'_, NightWatchman>, me: Me) {
    let mut p = h.plan();
    p.look_top(me.owner(), 5);
    p.pick(DiscardLooked { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardLooked {
    owner: Player,
}

impl Selects<NightWatchman> for DiscardLooked {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let looked = s.size(Loc::DeckTop(self.owner, 5)) as u8;
        SetSpec { from: Loc::DeckTop(self.owner, 5), min: 0, max: looked }
    }

    fn take(self, h: Hook<'_, NightWatchman>, sel: Selection) -> Spent {
        let looked = h.state().size(Loc::DeckTop(self.owner, 5)) as u8;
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

impl Then<NightWatchman> for Arrange {
    fn resume(self, h: Hook<'_, NightWatchman>) {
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

impl Decide<NightWatchman> for Place {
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

    fn resume(self, h: Hook<'_, NightWatchman>, card: Slot) {
        let mut p = h.plan();
        p.place_known(self.owner, card, self.at, self.kept);
        p.then(Arrange { owner: self.owner, at: self.at + 1, kept: self.kept });
    }
}

frames!(NightWatchman => enum Frame {
    pick DiscardLooked(DiscardLooked),
    then Arrange(Arrange),
    ask Place(Place),
});
holds!(DiscardLooked { owner });
holds!(Arrange { owner, at, kept });
holds!(Place { owner, at, kept });

