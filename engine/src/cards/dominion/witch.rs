//! Two cards; every other player gains a Curse, in turn order (Dominion2nd p.9).

use crate::card::prelude::*;

pub(crate) struct Witch;

impl Behavior for Witch {
    const ID: CardId = id::WITCH;
    const PLAY: Option<PlayFn> = Some(play);
}

fn play(h: Hook<'_>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim for Hit {
    fn hit(self, h: Hook<'_>, attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

frames!(Witch => enum Frame {
    then Each(EachOther<Hit>),
});
