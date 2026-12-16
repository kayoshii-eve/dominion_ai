use crate::card::prelude::*;

pub(crate) struct Militia;

impl Behavior for Militia {
    const ID: CardId = id::MILITIA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Militia>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

/// Per victim: a hand above three cards is cut back to three by discarding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Militia> for Hit {
    fn hit(self, h: Hook<'_, Militia>, attacker: Me, victim: Player) {
        let n = h.hand_size(victim);
        if n > 3 {
            let excess = (n - 3) as u8;
            h.plan().pick(DiscardDown { victim, excess });
        }
    }
}

/// The victim picks the cards to discard: one kind per decision, then the engine hands the
/// whole set over once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
    excess: u8,
}

impl Selects<Militia> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, Militia>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Militia => enum Frame {
    then Each(EachOther<Hit>),
    pick Discard(DiscardDown),
});
