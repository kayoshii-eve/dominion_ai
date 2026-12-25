//! Two Coffers; then a card of the hand may be trashed. If one is, any number of Coffers are
//! returned, for no coin, and a card costing up to the trashed card's cost plus that number is
//! gained (CornucopiaGuilds-2024 p.3, p.4). The number is asked one Coffers at a time, after all
//! the trash sets off; the ordinary move that spends a Coffers is offered beside it.

use crate::card::prelude::*;

pub(crate) struct Butcher;

impl Behavior for Butcher {
    const ID: CardId = id::BUTCHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Butcher>, me: Me) {
    let mut p = h.plan();
    p.add_coffers(me.owner(), 2);
    p.ask(MayTrash { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MayTrash {
    owner: Player,
}

impl Decide<Butcher> for MayTrash {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Butcher>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let limit = h.state().cost_of(card);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(Return { owner: self.owner, limit });
    }
}

modes!(
    pub(crate) enum More {
        Enough,
        One,
    }
);

/// `limit`: the trashed card's cost and the Coffers returned so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Return {
    owner: Player,
    limit: Cost,
}

impl Decide<Butcher> for Return {
    type Answer = More;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: More) -> bool {
        a == More::Enough || s.coffers(self.owner) > 0
    }

    fn resume(self, h: Hook<'_, Butcher>, a: More) {
        let mut p = h.plan();
        match a {
            More::Enough => p.ask(Gain { owner: self.owner, limit: self.limit }),
            More::One => {
                p.remove_coffers(self.owner, 1);
                p.ask(Return { owner: self.owner, limit: self.limit.plus(1) });
            }
        }
    }
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gain {
    owner: Player,
    limit: Cost,
}

impl Decide<Butcher> for Gain {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.limit)
    }

    fn resume(self, h: Hook<'_, Butcher>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Butcher => enum Frame {
    ask MayTrash(MayTrash),
    ask Return(Return),
    ask Gain(Gain),
});
holds!(MayTrash { owner });
holds!(Return { owner } cards { limit });
holds!(Gain { owner } cards { limit });
