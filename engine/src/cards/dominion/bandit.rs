//! The player gains a Gold. Every other player turns the top two deck cards face up, trashes
//! one of them that is a Treasure but not a Copper if there is one, and discards the rest
//! (Dominion2nd p.12).

use crate::card::prelude::*;

pub(crate) struct Bandit;

impl Behavior for Bandit {
    const ID: CardId = id::BANDIT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Bandit>, me: Me) {
    let gold = h.state().slot_of(id::GOLD);
    let mut p = h.plan();
    if let Some(gold) = gold {
        p.gain(me.owner(), gold, GainTo::Discard);
    }
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Bandit> for Hit {
    /// The discard is written after the ask, so it runs whether or not the ask had a choice.
    fn hit(self, h: Hook<'_, Bandit>, attacker: Me, victim: Player) {
        let mut p = h.plan();
        p.reveal_top(victim, 2);
        p.ask(TrashOne { victim });
        p.discard_aside(victim);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    victim: Player,
}

impl Decide<Bandit> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, s: &State) -> Among {
        Among::zone(Loc::Aside(self.victim))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card, Whose::Player(self.victim)).has(Types::TREASURE) && s.id(card) != id::COPPER
    }

    fn resume(self, h: Hook<'_, Bandit>, card: Slot) {
        h.plan().trash(self.victim, card, Loc::Aside(self.victim));
    }
}

frames!(Bandit => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});
