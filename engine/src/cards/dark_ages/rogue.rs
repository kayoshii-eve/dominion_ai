//! Two coins. With a card of 3 to 6 coins in the trash as it is played, one is gained; otherwise the
//! other player reveals two, trashes one of 3 to 6 coins of their choice and discards the rest
//! (`docs/rules/cards/dark_ages.md`, Rogue).

use crate::card::prelude::*;

pub(crate) struct Rogue;

impl Behavior for Rogue {
    const ID: CardId = id::ROGUE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Coins only: a Potion or Debt puts a cost outside the range.
fn in_range(s: &State, card: Slot) -> bool {
    let cost = s.cost_of(card);
    cost.coins >= 3 && cost.le(Cost::coins(6))
}

fn play(h: Hook<'_, Rogue>, me: Me) {
    let robs = h.state().any(Loc::Trash, &|k| in_range(h.state(), k));
    let mut p = h.plan();
    p.add_coins(2);
    if robs {
        p.ask(FromTrash { owner: me.owner() });
    } else {
        p.attack_others(me, Hit);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromTrash {
    owner: Player,
}

impl Decide<Rogue> for FromTrash {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Trash)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        in_range(s, card)
    }

    fn resume(self, h: Hook<'_, Rogue>, card: Slot) {
        h.plan().gain_from_trash(self.owner, card, GainTo::Discard);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Rogue> for Hit {
    /// The discard is written after the ask, so it runs whether or not the ask had a choice.
    fn hit(self, h: Hook<'_, Rogue>, _attacker: Me, victim: Player) {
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

impl Decide<Rogue> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Aside(self.victim))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        in_range(s, card)
    }

    fn resume(self, h: Hook<'_, Rogue>, card: Slot) {
        h.plan().trash(self.victim, card, Loc::Aside(self.victim));
    }
}

frames!(Rogue => enum Frame {
    then Each(EachOther<Hit>),
    ask FromTrash(FromTrash),
    ask TrashOne(TrashOne),
});
holds!(Hit {});
holds!(FromTrash { owner });
holds!(TrashOne { victim });
