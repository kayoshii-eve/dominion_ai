//! Played: one card, one more Action, a Rats gained, then a card that is not a Rats trashed from
//! hand, or the hand shown when it has none. Trashed itself, it draws its trasher a card
//! (Dominion-Rules-DarkAges p.9).

use crate::card::prelude::*;

pub(crate) struct Rats;

impl Behavior for Rats {
    const ID: CardId = id::RATS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn play(h: Hook<'_, Rats>, me: Me) {
    let owner = me.owner();
    let rats = h.state().slot_of(id::RATS);
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(1);
    if let Some(rats) = rats {
        p.gain(owner, rats, GainTo::Discard);
    }
    p.then(Gained { owner });
}

fn trashed(h: Hook<'_, Rats>, f: Fired) {
    h.plan().draw(f.player, 1);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    owner: Player,
}

impl Then<Rats> for Gained {
    fn resume(self, h: Hook<'_, Rats>) {
        let s = h.state();
        let rats = s.slot_of(id::RATS).map_or(0, |k| s.count(Loc::Hand(self.owner), k));
        let other = h.hand_size(self.owner) > u16::from(rats);
        let mut p = h.plan();
        if other {
            p.ask(TrashOne { owner: self.owner });
        } else {
            p.reveal_hand(self.owner);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Rats> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.id(card) != id::RATS
    }

    fn resume(self, h: Hook<'_, Rats>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Rats => enum Frame {
    then Gained(Gained),
    ask TrashOne(TrashOne),
});
holds!(Gained { owner });
holds!(TrashOne { owner });
