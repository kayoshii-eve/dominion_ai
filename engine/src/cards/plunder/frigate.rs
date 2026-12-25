//! Three coins. Until its player's next turn, the other player discards down to four cards after each
//! Action card they play has resolved (`docs/rules/cards/plunder.md`, Frigate).

use crate::card::prelude::*;

pub(crate) struct Frigate;

impl Behavior for Frigate {
    const ID: CardId = id::FRIGATE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Frigate>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    p.add_coins(3);
    if lasts {
        p.attack_others(me, Hit);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Frigate> for Hit {
    fn hit(self, h: Hook<'_, Frigate>, attacker: Me, _victim: Player) {
        h.plan().each_time_for_others(attacker, When::ActionResolved, Acted);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Acted;

impl Later<Frigate> for Acted {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        s.size(Loc::Hand(f.subject)) > 4
    }

    fn resume(self, h: Hook<'_, Frigate>, f: Fired) {
        h.plan().pick(DiscardDown { victim: f.subject });
    }
}

/// Per victim: a hand above four cards is cut back by discarding. The number and the top card are
/// public, the rest hidden (assumption, Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
}

impl Selects<Frigate> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, s: &State) -> SetSpec {
        let excess = s.size(Loc::Hand(self.victim)).saturating_sub(4).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.victim), min: excess, max: excess }
    }

    fn take(self, h: Hook<'_, Frigate>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Frigate => enum Frame {
    then Each(EachOther<Hit>),
    each Acted(Acted),
    pick Discard(DiscardDown),
});
holds!(Hit {});
holds!(Acted {});
holds!(DiscardDown { victim });
