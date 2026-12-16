//! Optionally the player puts a Treasure in hand into the trash; if so, gains into hand a Supply
//! Treasure whose cost is at most three coins above it. No trash, no gain (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Mine;

impl Behavior for Mine {
    const ID: CardId = id::MINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Mine>, me: Me) {
    h.plan().ask(TrashTreasure { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashTreasure {
    owner: Player,
}

impl Decide<Mine> for TrashTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c, Whose::Player(self.owner)).has(Types::TREASURE))
    }

    /// The cap is read before the trash step, from the card still in hand.
    fn resume(self, h: Hook<'_, Mine>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let cap = h.state().cost_of(card).plus(3);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainTreasure { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainTreasure {
    owner: Player,
    cap: Cost,
}

impl Decide<Mine> for GainTreasure {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card, Whose::Nobody).has(Types::TREASURE) && s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Mine>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

frames!(Mine => enum Frame {
    ask TrashTreasure(TrashTreasure),
    ask GainTreasure(GainTreasure),
});
