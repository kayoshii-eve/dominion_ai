//! A Way. Two cards in place of the played card's own instructions (the saved Japanese wiki page
//! on the expansion).

use crate::card::prelude::*;

pub(crate) struct WayOfTheOtter;

impl Behavior for WayOfTheOtter {
    const ID: CardId = id::WAY_OF_THE_OTTER;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheOtter>, me: Me) {
    h.plan().draw(me.owner(), 2);
}

frames!(WayOfTheOtter => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_OTTER);

    fn game(hand: &[CardId], top: &[CardId], rest: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(&["Smithy"], &["Way of the Otter"], &[]);
        g.arrange(P0, hand, top, rest, discard);
        g.action_phase();
        g
    }

    /// Two cards, with the discard pile shuffled in the middle; then with nothing to draw.
    #[test]
    fn draws_two_with_a_reshuffle_and_with_nothing_to_draw() {
        let mut g = game(&[id::SMITHY], &[id::GOLD], &[], &[id::ESTATE, id::ESTATE]);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 2, 1));

        let mut g = game(&[id::SMITHY], &[], &[], &[]);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 0));
    }

    /// The two cards drawn are known to their owner only.
    #[test]
    fn the_draw_is_hidden() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = game(&[id::SMITHY], &[x, id::COPPER], &[y, id::COPPER], &[]);
            g.play(id::SMITHY);
            g
        });
        a.step(WAY);
        b.step(WAY);
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "the other player told them apart");
    }
}
