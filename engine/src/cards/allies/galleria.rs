//! Three coins; for the rest of the turn a Buy for each card costing three or four coins its
//! player gains, the cost as it is at the gain and with no Potion or Debt
//! (`docs/rules/cards/allies.md`, Galleria).

use crate::card::prelude::*;

pub(crate) struct Galleria;

impl Behavior for Galleria {
    const ID: CardId = id::GALLERIA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Galleria>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.each_time(me.owner(), When::Gain, ThreeOrFour);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ThreeOrFour;

impl Later<Galleria> for ThreeOrFour {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|card| [Cost::coins(3), Cost::coins(4)].contains(&s.cost_of(card)))
    }

    fn resume(self, h: Hook<'_, Galleria>, _f: Fired) {
        h.plan().add_buys(1);
    }
}

frames!(Galleria => enum Frame {
    each ThreeOrFour(ThreeOrFour),
});
holds!(ThreeOrFour {});
