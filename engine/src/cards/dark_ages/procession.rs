//! An Action card of the hand that is no Duration may be played twice. Then it is trashed, and an
//! Action costing exactly one coin more is gained, if there is one. The gain comes also when the
//! card has left play before the trash (DA p.8-9).

use crate::card::prelude::*;

pub(crate) struct Procession;

impl Behavior for Procession {
    const ID: CardId = id::PROCESSION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Procession {}

fn play(h: Hook<'_, Procession>, me: Me) {
    h.plan().ask(Choose { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Procession> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.map(|card| s.types_of(card)).is_none_or(|t| t.has(Types::ACTION) && !t.has(Types::DURATION))
    }

    fn resume(self, h: Hook<'_, Procession>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2).after(PlayedTwice { owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayedTwice {
    owner: Player,
}

impl After<Procession> for PlayedTwice {
    fn resume(self, h: Hook<'_, Procession>, o: Outcome) {
        let Some(play) = o.play else { return };
        let mut p = h.plan();
        p.trash_played(play);
        p.ask(GainOneMore { owner: self.owner, card: play.card() });
    }
}

/// Costs are read at the gain, after what the trash set off (DA p.8-9): the played card's too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainOneMore {
    owner: Player,
    card: Slot,
}

impl Decide<Procession> for GainOneMore {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION) && s.cost_of(card) == s.cost_of(self.card).plus(1)
    }

    fn resume(self, h: Hook<'_, Procession>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Procession => enum Frame {
    ask Choose(Choose),
    after PlayedTwice(PlayedTwice),
    ask GainOneMore(GainOneMore),
});
holds!(Choose { me });
holds!(PlayedTwice { owner });
holds!(GainOneMore { owner } cards { card });
