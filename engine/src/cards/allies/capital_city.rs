//! A card and two Actions; then two cards may be discarded for two coins, and then two coins may
//! be paid for two cards (`docs/rules/cards/allies.md`, Capital City).

use crate::card::prelude::*;

pub(crate) struct CapitalCity;

impl Behavior for CapitalCity {
    const ID: CardId = id::CAPITAL_CITY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, CapitalCity>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(2);
    p.ask(Choose { owner });
}

modes!(
    pub(crate) enum Accept {
        Yes,
    }
);

/// Whether to discard, a choice with one card too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<CapitalCity> for Choose {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<Accept>) -> bool {
        a.is_none() || s.size(Loc::Hand(self.owner)) > 0
    }

    fn resume(self, h: Hook<'_, CapitalCity>, a: Option<Accept>) {
        let mut p = h.plan();
        match a {
            Some(_) => p.pick(Discard { owner: self.owner }),
            None => p.ask(Pay { owner: self.owner }),
        }
    }
}

/// Two cards, or the only one, discarded at once; coins for two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<CapitalCity> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, CapitalCity>, sel: Selection) -> Spent {
        let two = sel.len() == 2;
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        if two {
            p.add_coins(2);
        }
        p.ask(Pay { owner: self.owner });
        spent
    }
}

/// Two coins the player has, for two cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pay {
    owner: Player,
}

impl Decide<CapitalCity> for Pay {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<Accept>) -> bool {
        a.is_none() || s.turn_coins() >= 2
    }

    fn resume(self, h: Hook<'_, CapitalCity>, a: Option<Accept>) {
        if a.is_some() {
            let mut p = h.plan();
            p.pay_coins(2);
            p.draw(self.owner, 2);
        }
    }
}

frames!(CapitalCity => enum Frame {
    ask Choose(Choose),
    pick Discard(Discard),
    ask Pay(Pay),
});
holds!(Choose { owner });
holds!(Discard { owner });
holds!(Pay { owner });
