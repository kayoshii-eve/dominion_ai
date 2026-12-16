//! At game end, one point per full ten cards the owner has, wherever they are: hand, deck,
//! discard pile, in play, on mats, or set aside (Dominion2nd p.12, Dominion-Adventures-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Gardens;

impl Behavior for Gardens {
    const ID: CardId = id::GARDENS;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    (s.owned(p) / 10) as i16
}

frames!(Gardens => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion2nd p.12: one point per full ten cards the owner has, rounded down: 9 cards 0,
    /// 10 cards 1, 29 cards 2, 37 cards 3 (the rulebook's example), for each Gardens.
    #[test]
    fn gardens_is_worth_one_point_per_full_ten_cards() {
        for (cards, each) in [(9, 0), (10, 1), (29, 2), (37, 3)] {
            let mut g = Game::new(&["Gardens"]);
            let coppers = vec![id::COPPER; cards - 2];
            g.arrange(P0, &[id::GARDENS], &[], &coppers, &[id::GARDENS]);
            assert_eq!(g.s.owned(P0) as usize, cards);
            assert_eq!(g.vp()[0], 2 * each, "{cards} cards, two Gardens");
        }
    }

    /// Dominion2nd p.6, p.12: every card counts wherever it is: hand, deck, discard pile, and the
    /// cards in play.
    #[test]
    fn gardens_counts_cards_in_every_zone() {
        let mut g = Game::new(&["Gardens", "Village"]);
        g.arrange(P0, &[id::GARDENS, id::VILLAGE, id::COPPER], &[id::COPPER; 3], &[id::COPPER; 2], &[id::COPPER; 2]);
        assert_eq!((g.s.owned(P0), g.vp()[0]), (10, 1));
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!((g.size(Loc::InPlay(P0)), g.s.owned(P0), g.vp()[0]), (1, 10, 1), "the Village in play counts");
    }

    /// Dominion2nd p.3: a Victory kingdom pile holds 8 cards with two players; Gardens is not
    /// played.
    #[test]
    fn gardens_has_eight_cards_and_is_never_offered_to_play() {
        let mut g = Game::new(&["Gardens"]);
        assert_eq!(g.count(Loc::Supply, id::GARDENS), 8);
        g.arrange(P0, &[id::GARDENS], &[], &[], &[]);
        g.action_phase();
        assert!(g.past_actions(), "no Action to play");
    }
}
