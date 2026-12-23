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

    /// The other player reads the same of two worlds that differ under the top of the discard pile,
    /// until a Settlers is shown.
    #[test]
    fn the_other_player_learns_only_the_settlers_taken() {
        let world = |under: CardId, below: CardId| {
            let mut g = Game::new(&["Settlers"]);
            let deck = [id::SILVER, id::SILVER, below];
            g.arrange(P0, &[id::BUSTLING_VILLAGE], &deck, &[], &[id::SETTLERS, under, id::GOLD]);
            g.hide_discard(P0);
            g.action_phase();
            g.play(id::BUSTLING_VILLAGE);
            g
        };
        let (a, b) = (world(id::ESTATE, id::DUCHY), world(id::DUCHY, id::ESTATE));
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        let after = |mut g: Game| {
            g.step(card(id::SETTLERS));
            g
        };
        assert_eq!(after(a).s.observe(P1), after(b).s.observe(P1));
    }

    /// Throne Room asks twice, Royal Carriage asks again after the first play.
    #[test]
    fn under_throne_room_and_royal_carriage() {
        for by in [id::THRONE_ROOM, id::ROYAL_CARRIAGE] {
            let mut g = Game::new(&["Settlers", "Throne Room", "Royal Carriage"]);
            let discard = [id::SETTLERS, id::SETTLERS];
            g.arrange(P0, &[by, id::BUSTLING_VILLAGE], &[id::ESTATE; 4], &[], &discard);
            if by == id::ROYAL_CARRIAGE {
                g.arrange(P0, &[id::BUSTLING_VILLAGE], &[id::ESTATE; 4], &[], &discard);
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            g.action_phase();
            if by == id::THRONE_ROOM {
                g.play(by);
                g.step(card(id::BUSTLING_VILLAGE));
            } else {
                g.play(id::BUSTLING_VILLAGE);
            }
            g.step(card(id::SETTLERS));
            if by == id::ROYAL_CARRIAGE {
                g.step(card(by));
            }
            g.step(card(id::SETTLERS));
            assert_eq!((g.count(Loc::Hand(P0), id::SETTLERS), g.actions()), (2, 6), "{}", by.name());
        }
    }
}
