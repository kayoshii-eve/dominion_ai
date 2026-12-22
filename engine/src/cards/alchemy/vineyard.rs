//! At game end, one point per full three Action cards its owner has, wherever they are
//! (Dominion-Alchemy-Rules p.6). No one's turn is in progress then, so an Estate is not an
//! Action whatever its owner bought (`docs/rules/cards/adventures.md`, Inheritance).

use crate::card::prelude::*;

pub(crate) struct Vineyard;

impl Behavior for Vineyard {
    const ID: CardId = id::VINEYARD;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    (s.owned_printed(p, Types::ACTION) / 3) as i16
}

frames!(Vineyard => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 3] = ["Vineyard", "Village", "Possession"];

    /// One point per full three Action cards for each Vineyard: five Actions are one, six are
    /// two, in hand, deck, discard pile, play and Tavern mat.
    #[test]
    fn a_point_per_three_actions_in_every_zone() {
        for (actions, each) in [(0, 0), (2, 0), (3, 1), (5, 1), (6, 2)] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::VINEYARD], &[], &vec![id::VILLAGE; actions], &[id::VINEYARD]);
            assert_eq!(g.vp()[0], 2 * each, "{actions} Actions, two Vineyards");
        }
        let mut g = Game::new(&["Vineyard", "Village", "Royal Carriage"]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::VINEYARD, id::VILLAGE, id::VILLAGE], &[], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!((g.count(Loc::InPlay(P0), id::VILLAGE), g.vp()[0]), (1, 1), "mat, hand and play");
    }

    #[test]
    fn it_has_eight_cards_and_is_never_offered_to_play() {
        let mut g = Game::new(&PILES);
        assert_eq!(g.count(Loc::Supply, id::VINEYARD), 8);
        g.arrange(P0, &[id::VINEYARD], &[], &[], &[]);
        g.action_phase();
        assert!(g.past_actions());
    }

    /// The card under the Estate token is the player's Action; the Estates are not Actions at
    /// the end of the game, also while the buyer's turn is in progress.
    #[test]
    fn under_inheritance_the_set_aside_card_counts_and_the_estates_do_not() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        let rest = [id::ESTATE, id::ESTATE, id::ESTATE, id::VILLAGE];
        g.arrange(P0, &[id::VINEYARD], &[], &rest, &[]);
        assert_eq!(g.vp(), [3 + 0, 3], "two Actions: the Village held and the one set aside");
        g.arrange(P0, &[id::VINEYARD, id::VILLAGE], &[], &rest, &[]);
        assert_eq!(g.vp()[0], 3 + 1);
    }

    /// Cards a possessed turn set aside are still their owner's.
    #[test]
    fn cards_set_aside_in_a_possessed_turn_count() {
        let mut g = Game::new(&["Vineyard", "Village", "Possession", "Chapel"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::CHAPEL, id::VILLAGE, id::VINEYARD], &[id::VILLAGE, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.ask_everything();
        let before = g.vp()[1];
        g.play(id::CHAPEL);
        g.step(card(id::VILLAGE));
        g.step(Choice::Stop);
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::VILLAGE), 1);
        assert_eq!(g.vp()[1], before);
    }

    /// The points of the game's result are the engine's score at the end.
    #[test]
    fn the_result_counts_them() {
        let mut g = Game::new(&PILES);
        g.drain(id::PROVINCE, 8);
        g.arrange(P0, &[id::VINEYARD, id::VILLAGE, id::VILLAGE, id::VILLAGE], &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        let result = g.s.status().over().expect("no Province is left");
        assert_eq!(result.vp[0], 1);
    }
}
