//! A card costing up to four is gained; its types give an Action, a coin and a card. What a
//! possessor gains instead gives nothing.

use crate::card::prelude::*;

pub(crate) struct Ironworks;

impl Behavior for Ironworks {
    const ID: CardId = id::IRONWORKS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Ironworks>, me: Me) {
    h.plan().ask(GainUpTo { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<Ironworks> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Ironworks>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard).after(Gained { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gained {
    owner: Player,
}

impl After<Ironworks> for Gained {
    fn resume(self, h: Hook<'_, Ironworks>, did: Outcome) {
        let Some(card) = did.card.filter(|_| did.moved > 0) else { return };
        let types = h.state().types_of(card);
        let mut p = h.plan();
        if types.has(Types::ACTION) {
            p.add_actions(1);
        }
        if types.has(Types::TREASURE) {
            p.add_coins(1);
        }
        if types.has(Types::VICTORY) {
            p.draw(self.owner, 1);
        }
    }
}

frames!(Ironworks => enum Frame {
    ask GainUpTo(GainUpTo),
    after Gained(Gained),
});
holds!(GainUpTo { owner });
holds!(Gained { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    fn gain(c: CardId) -> Game {
        let mut g = Game::new(&["Ironworks", "Mill", "Possession"]);
        g.arrange(P0, &[id::IRONWORKS], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::IRONWORKS);
        g.step(card(c));
        g
    }

    /// Each type of the card gained gives its part; a Mill has two.
    #[test]
    fn what_the_gained_card_is_decides_what_it_gives() {
        let g = gain(id::MILL);
        assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (1, 0, 1));
        let g = gain(id::SILVER);
        assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (0, 1, 0));
        let g = gain(id::CURSE);
        assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (0, 0, 0));
    }

    /// In a possessed turn the possessor gains and nothing is given.
    #[test]
    fn in_a_possessed_turn_it_gives_nothing() {
        let mut g = Game::new(&["Ironworks", "Mill", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::IRONWORKS], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::IRONWORKS);
        g.step(card(id::MILL));
        assert_eq!((g.actions(), g.size(Loc::Hand(P1)), g.count(Loc::Discard(P0), id::MILL)), (0, 0, 1));
    }

    /// An Estate gained by an Inheritance owner in their own turn is an Action and a Victory.
    #[test]
    fn an_inherited_estate_gives_an_action_and_a_card() {
        let mut g = Game::traits(&["Ironworks", "Village"], &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::IRONWORKS], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::IRONWORKS);
        g.step(card(id::ESTATE));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (1, 1));
    }

    /// Four coins alone: no card with a Potion in its cost.
    #[test]
    fn no_potion_cost() {
        let mut g = Game::new(&["Ironworks", "University"]);
        g.ask_everything();
        g.arrange(P0, &[id::IRONWORKS], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::IRONWORKS);
        g.refused(card(id::UNIVERSITY));
    }
}
