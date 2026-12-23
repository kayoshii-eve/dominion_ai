//! A card and three Actions; then the player looks through the discard pile and may take a Settlers
//! from it into the hand, revealed (Dominion-Empires-Rules p.7).

use crate::card::prelude::*;

pub(crate) struct BustlingVillage;

impl Behavior for BustlingVillage {
    const ID: CardId = id::BUSTLING_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, BustlingVillage>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(3);
    p.look_discard(me.owner());
    p.ask(Find { owner: me.owner() });
}

/// A Settlers of the discard pile, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Find {
    owner: Player,
}

impl Decide<BustlingVillage> for Find {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.id(card) == id::SETTLERS)
    }

    fn resume(self, h: Hook<'_, BustlingVillage>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().discard_to_hand(self.owner, card);
        }
    }
}

frames!(BustlingVillage => enum Frame {
    ask Find(Find),
});
holds!(Find { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Empires p.7: a card, three Actions, and a Settlers of the discard pile to the hand, shown; no
    /// other card can be taken.
    #[test]
    fn a_settlers_comes_back_from_the_discard_pile() {
        let mut g = Game::new(&["Settlers"]);
        let discard = [id::SETTLERS, id::BUSTLING_VILLAGE, id::COPPER];
        g.arrange(P0, &[id::BUSTLING_VILLAGE], &[id::ESTATE; 3], &[], &discard);
        g.action_phase();
        g.play(id::BUSTLING_VILLAGE);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (3, 1));
        g.accepted(&[Choice::Stop, card(id::SETTLERS)]);
        g.step(card(id::SETTLERS));
        assert_eq!((g.count(Loc::Hand(P0), id::SETTLERS), g.seen(P1, Loc::Hand(P0), id::SETTLERS)), (1, 1));
        assert_eq!(g.top_of_discard(P0), Some(id::COPPER));
    }
}
