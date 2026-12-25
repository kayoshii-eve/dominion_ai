//! A Treasure that does nothing as it is played. The next time its player gains an Action card, in
//! this turn or a later one, one Buy and three coins (`docs/rules/cards/plunder.md`, Abundance).

use crate::card::prelude::*;

pub(crate) struct Abundance;

impl Behavior for Abundance {
    const ID: CardId = id::ABUNDANCE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Abundance>, me: Me) {
    h.plan().next_time(me, When::Gain, Gained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained;

impl Later<Abundance> for Gained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|k| s.types_of(k).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Abundance>, f: Fired) {
        // In the other player's turn there is nobody to use them: the effect is used up.
        if h.state().turn_player() == f.player {
            let mut p = h.plan();
            p.add_buys(1);
            p.add_coins(3);
        }
    }
}

frames!(Abundance => enum Frame {
    later Gained(Gained),
});
holds!(Gained {});
