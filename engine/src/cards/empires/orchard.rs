//! A Landmark. At game end, 4 points for each differently named Action card a player has 3 or more copies of
//! (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct Orchard;

impl Behavior for Orchard {
    const ID: CardId = id::ORCHARD;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let mut points = 0;
    s.each_owned(p, &mut |_, types, n| {
        if types.has(Types::ACTION) && n >= 3 {
            points += 4;
        }
    });
    points
}

frames!(Orchard => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Orchard with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Village", "Smithy", "Nobles"], &["Orchard"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    /// Four points for a name from its third copy, once however many; only Actions, those with a
    /// second type among them.
    #[test]
    fn four_points_for_each_action_held_three_times() {
        assert_eq!(points(&[id::VILLAGE; 2], &[id::COPPER; 5]), 0);
        assert_eq!(points(&[id::VILLAGE; 3], &[]), 4);
        assert_eq!(points(&[id::VILLAGE; 3], &[id::VILLAGE; 3]), 4);
        assert_eq!(points(&[id::VILLAGE; 3], &[id::NOBLES; 3]), 8);
    }

    /// At the end of the game no one's turn is in progress: the Estates of a player who bought
    /// Inheritance are no Actions, also while the buyer's turn runs, and the card under the token
    /// is the player's.
    #[test]
    fn under_inheritance_the_estates_are_no_actions_and_the_card_set_aside_counts() {
        let mut g = Game::traits(&["Village"], &["Orchard", "Inheritance"], &[]);
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE, id::ESTATE, id::ESTATE, id::VILLAGE], &[], &[], &[]);
        assert_eq!(g.landmark_vp()[0], 0, "two Villages and three Estates");
        g.arrange(P0, &[id::VILLAGE, id::VILLAGE, id::ESTATE], &[], &[], &[]);
        assert_eq!(g.landmark_vp()[0], 4, "the third Village lies under the token");
    }
}
