//! An Omen: a Sun, a card and an Action, then the deck's top card is shown, which goes to the hand
//! when it costs up to three coins and stays otherwise (RisingSun-2024 p.6).

use crate::card::prelude::*;

pub(crate) struct Poet;

impl Behavior for Poet {
    const ID: CardId = id::POET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Poet>, me: Me) {
    let mut p = h.plan();
    p.take_sun(me.owner());
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.reveal_in_place(me.owner(), 1).after(Shown { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Poet> for Shown {
    fn resume(self, h: Hook<'_, Poet>, did: Outcome) {
        let Some(card) = did.card else { return };
        if h.state().cost_of(card).le(Cost::coins(3)) {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(Poet => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });
