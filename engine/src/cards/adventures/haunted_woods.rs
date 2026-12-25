//! Until its player's next turn, the other player puts their whole hand onto their deck, in the order
//! they choose, each time they gain a card they bought; at the start of that turn, three cards
//! (`docs/rules/cards/adventures.md`, Haunted Woods).

use crate::card::prelude::*;

pub(crate) struct HauntedWoods;

impl Behavior for HauntedWoods {
    const ID: CardId = id::HAUNTED_WOODS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, HauntedWoods>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    if lasts {
        p.attack_others(me, Hit);
    }
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<HauntedWoods> for Hit {
    fn hit(self, h: Hook<'_, HauntedWoods>, attacker: Me, _victim: Player) {
        h.plan().each_time_for_others(attacker, When::Gain, Bought);
    }
}

/// Not in a possessed turn: nobody gains a card they bought (Q-0102).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Bought;

impl Later<HauntedWoods> for Bought {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.bought && s.size(Loc::Hand(f.subject)) > 0
    }

    fn resume(self, h: Hook<'_, HauntedWoods>, f: Fired) {
        let mut p = h.plan();
        p.hand_leaves(f.subject);
        p.ask(PutOnDeck { owner: f.subject });
    }
}

/// One card of the hand at a time until it is empty: the last one put is on top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutOnDeck {
    owner: Player,
}

impl Decide<HauntedWoods> for PutOnDeck {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, HauntedWoods>, card: Slot) {
        let more = h.hand_size(self.owner) > 1;
        let mut p = h.plan();
        p.topdeck(self.owner, card);
        if more {
            p.ask(self);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<HauntedWoods> for NextTurn {
    fn resume(self, h: Hook<'_, HauntedWoods>, f: Fired) {
        h.plan().draw(f.player, 3);
    }
}

frames!(HauntedWoods => enum Frame {
    then Each(EachOther<Hit>),
    each Bought(Bought),
    ask PutOnDeck(PutOnDeck),
    later NextTurn(NextTurn),
});
holds!(Hit {});
holds!(Bought {});
holds!(PutOnDeck { owner });
holds!(NextTurn {});
