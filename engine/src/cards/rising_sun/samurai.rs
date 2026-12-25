//! The other player discards down to three cards, once. At the start of each of its player's later
//! turns, one coin, for the rest of the game: it stays in play (`docs/rules/cards/rising_sun.md`,
//! Samurai).

use crate::card::prelude::*;

pub(crate) struct Samurai;

impl Behavior for Samurai {
    const ID: CardId = id::SAMURAI;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Samurai>, me: Me) {
    let mut p = h.plan();
    p.attack_others(me, Hit);
    p.each_turn(me, Start);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Samurai> for Hit {
    fn hit(self, h: Hook<'_, Samurai>, _attacker: Me, victim: Player) {
        if h.hand_size(victim) > 3 {
            h.plan().pick(DiscardDown { victim });
        }
    }
}

/// Per victim: a hand above three cards is cut back by discarding. The number and the top card are
/// public, the rest hidden (assumption, Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
}

impl Selects<Samurai> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, s: &State) -> SetSpec {
        let excess = s.size(Loc::Hand(self.victim)).saturating_sub(3).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.victim), min: excess, max: excess }
    }

    fn take(self, h: Hook<'_, Samurai>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Start;

impl Later<Samurai> for Start {
    fn resume(self, h: Hook<'_, Samurai>, _: Fired) {
        h.plan().add_coins(1);
    }
}

frames!(Samurai => enum Frame {
    then Each(EachOther<Hit>),
    pick Discard(DiscardDown),
    each Start(Start),
});
holds!(Hit {});
holds!(DiscardDown { victim });
holds!(Start {});
