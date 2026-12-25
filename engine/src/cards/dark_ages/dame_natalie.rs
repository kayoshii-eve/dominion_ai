//! A card costing up to three may be gained, then the attack of the Knights
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct DameNatalie;

impl Behavior for DameNatalie {
    const ID: CardId = id::DAME_NATALIE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, DameNatalie>, me: Me) {
    let mut p = h.plan();
    p.ask(GainOne { owner: me.owner() });
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainOne {
    owner: Player,
}

impl Decide<DameNatalie> for GainOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.cost_of(card).le(Cost::coins(3)))
    }

    fn resume(self, h: Hook<'_, DameNatalie>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().gain(self.owner, card, GainTo::Discard);
        }
    }
}

knight!(DameNatalie);

frames!(DameNatalie => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
    ask GainOne(GainOne),
});
holds!(GainOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// The gain may be declined, takes a card of three coins at most, and comes before the attack.
    #[test]
    fn a_card_of_up_to_three_may_be_gained_first() {
        let mut g = Game::new(&["Dame Anna", "Village", "Militia"]);
        g.arrange(P0, &[id::DAME_NATALIE], &[], &[], &[]);
        g.arrange(P1, &[], &[id::GOLD, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::DAME_NATALIE);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::DAME_NATALIE), 2)));
        let legal = g.legal();
        assert!(legal.contains(&card(id::VILLAGE)) && legal.contains(&Choice::Stop));
        assert!(!legal.contains(&card(id::MILITIA)) && g.count(Loc::Trash, id::GOLD) == 0);
        let mut none = g;
        g.step(card(id::VILLAGE));
        none.step(Choice::Stop);
        assert_eq!([&g, &none].map(|g| g.count(Loc::Discard(P0), id::VILLAGE)), [1, 0]);
        assert_eq!([&g, &none].map(|g| g.count(Loc::Trash, id::GOLD)), [1, 1]);
    }
}
