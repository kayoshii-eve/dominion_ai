//! Two Coffers. Each other player with five or more cards in hand discards one costing two coins
//! or more, or shows the hand (Dominion-Renaissance-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct Villain;

impl Behavior for Villain {
    const ID: CardId = id::VILLAIN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Villain>, me: Me) {
    let mut p = h.plan();
    p.add_coffers(me.owner(), 2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Villain> for Hit {
    fn hit(self, h: Hook<'_, Villain>, _attacker: Me, victim: Player) {
        if h.hand_size(victim) < 5 {
            return;
        }
        let s = h.state();
        let holds = s.any(Loc::Hand(victim), &|c| s.cost_of(c).coins >= 2);
        let mut p = h.plan();
        if holds {
            p.ask(Discard { victim });
        } else {
            p.reveal_hand(victim);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    victim: Player,
}

impl Decide<Villain> for Discard {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).coins >= 2
    }

    fn resume(self, h: Hook<'_, Villain>, card: Slot) {
        h.plan().discard(self.victim, card, Loc::Hand(self.victim));
    }
}

frames!(Villain => enum Frame {
    then Each(EachOther<Hit>),
    ask Discard(Discard),
});
holds!(Hit {});
holds!(Discard { victim });
