//! A Way. One Action, the whole hand discarded, then three cards, the last two also when there
//! was nothing to discard (Menagerie rulebook 2025 p.13).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMole;

impl Behavior for WayOfTheMole {
    const ID: CardId = id::WAY_OF_THE_MOLE;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheMole>, me: Me) {
    let cards = h.hand_size(me.owner());
    let mut p = h.plan();
    p.add_actions(1);
    if cards > 0 {
        p.pick(DiscardHand { owner: me.owner() });
    }
    p.draw(me.owner(), 3);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardHand {
    owner: Player,
}

impl Selects<WayOfTheMole> for DiscardHand {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, WayOfTheMole>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(WayOfTheMole => enum Frame {
    pick DiscardHand(DiscardHand),
});
holds!(DiscardHand { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_MOLE);

    /// A game with this Way alone; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Mole"], &[]);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    /// The discard goes before the draw, and a short deck is reshuffled from it.
    #[test]
    fn discards_the_hand_then_draws_three() {
        let mut g = game(&["Smithy"], &[id::SMITHY, id::ESTATE, id::ESTATE], &[id::COPPER], &[]);
        g.play(id::SMITHY);
        g.step(WAY);
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::WAY_OF_THE_MOLE)) {
            g.step(card(id::ESTATE));
        }
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (1, 3));
        assert_eq!(g.size(Loc::Deck(P0)) + g.size(Loc::Discard(P0)), 0);
    }

    #[test]
    fn draws_three_with_no_card_to_discard() {
        let mut g = game(&["Smithy"], &[id::SMITHY], &[id::COPPER; 5], &[]);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (1, 3));
    }

    /// Of the hand discarded together the other player learns the number and the top card, and
    /// of the three drawn nothing: the worlds swap a discarded card under the top with the first
    /// card drawn.
    #[test]
    fn the_other_player_learns_only_the_number_and_the_top_of_the_discarded_hand() {
        let [a, b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = game(&["Smithy"], &[id::SMITHY, x, id::COPPER], &[y, id::COPPER, id::COPPER], &[]);
            g.play(id::SMITHY);
            g.step(WAY);
            g
        });
        assert_eq!((a.size(Loc::Discard(P0)), a.top_of_discard(P0)), (2, Some(id::COPPER)));
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "the other player told them apart");
    }
}
