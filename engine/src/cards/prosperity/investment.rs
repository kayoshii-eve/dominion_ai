//! A Treasure: trash a card of the hand, then either a coin, or trash this and, if it went, reveal
//! the hand for a victory token per differently named Treasure
//! (`docs/rules/cards/prosperity.md`, Investment).

use crate::card::prelude::*;

pub(crate) struct Investment;

impl Behavior for Investment {
    const ID: CardId = id::INVESTMENT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Investment>, me: Me) {
    let mut p = h.plan();
    p.ask(TrashOne { owner: me.owner() });
    p.ask(Choose { me });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Investment> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Investment>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

modes!(
    pub(crate) enum Gains {
        Coin,
        TrashThis,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Investment> for Choose {
    type Answer = Gains;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Investment>, a: Gains) {
        let mut p = h.plan();
        match a {
            Gains::Coin => {
                p.add_coins(1);
            }
            Gains::TrashThis => p.trash_this(self.me).after(Trashed { owner: self.me.owner() }),
        }
    }
}

/// The hand as it is after the trash and all it set off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    owner: Player,
}

impl After<Investment> for Trashed {
    fn resume(self, h: Hook<'_, Investment>, did: Outcome) {
        if did.moved == 0 {
            return;
        }
        let s = h.state();
        let mut treasures = 0i8;
        s.each_kind(Loc::Hand(self.owner), &mut |k| treasures += i8::from(s.types_of(k).has(Types::TREASURE)));
        let mut p = h.plan();
        p.reveal_hand(self.owner);
        p.add_vp(self.owner, treasures);
    }
}

frames!(Investment => enum Frame {
    ask TrashOne(TrashOne),
    ask Choose(Choose),
    after Trashed(Trashed),
});
holds!(TrashOne { owner });
holds!(Choose { me });
holds!(Trashed { owner });
