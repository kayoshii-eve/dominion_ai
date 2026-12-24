//! An Omen: a Sun, a card and two Actions; two cards may be discarded for a card. With one card in
//! hand it may be discarded, and draws nothing (RisingSun-2024 p.7).

use crate::card::prelude::*;

pub(crate) struct RusticVillage;

impl Behavior for RusticVillage {
    const ID: CardId = id::RUSTIC_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RusticVillage>, me: Me) {
    let mut p = h.plan();
    p.take_sun(me.owner());
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.ask(Offer { owner: me.owner() });
}

modes!(
    pub(crate) enum Accept {
        DiscardTwo,
    }
);

/// Stop declines. Not offered an empty hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    owner: Player,
}

impl Decide<RusticVillage> for Offer {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<Accept>) -> bool {
        a.is_none() || s.size(Loc::Hand(self.owner)) > 0
    }

    fn resume(self, h: Hook<'_, RusticVillage>, a: Option<Accept>) {
        if a.is_some() {
            h.plan().pick(DiscardTwo { owner: self.owner });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    owner: Player,
}

impl Selects<RusticVillage> for DiscardTwo {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, RusticVillage>, sel: Selection) -> Spent {
        let two = sel.len() == 2;
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        if two {
            p.draw(self.owner, 1);
        }
        spent
    }
}

frames!(RusticVillage => enum Frame {
    ask Offer(Offer),
    pick DiscardTwo(DiscardTwo),
});
holds!(Offer { owner });
holds!(DiscardTwo { owner });
