//! Three coins; the opponent gains a Curse. In a game with it a Curse is a Treasure too, whoever has it
//! and wherever it is (Prosperity-2022 p.4).

use crate::card::prelude::*;

pub(crate) struct Charlatan;

impl Behavior for Charlatan {
    const ID: CardId = id::CHARLATAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const MAKES: Option<(CardId, Types)> = Some((id::CURSE, Types::TREASURE));
}

fn play(h: Hook<'_, Charlatan>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Charlatan> for Hit {
    fn hit(self, h: Hook<'_, Charlatan>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

frames!(Charlatan => enum Frame {
    then Each(EachOther<Hit>),
});
holds!(Hit {});
