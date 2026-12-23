//! A Landmark. At game end, 2 points for each differently named card a player has (Dominion-Empires-Rules p.13).

use crate::card::prelude::*;

pub(crate) struct Museum;

impl Behavior for Museum {
    const ID: CardId = id::MUSEUM;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    2 * s.owned_names(p) as i16
}

frames!(Museum => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Museum with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Village", "Smithy"], &["Museum"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    #[test]
    fn two_points_for_each_name() {
        assert_eq!(points(&[id::COPPER; 3], &[]), 2);
        let five = [id::COPPER, id::ESTATE, id::CURSE, id::VILLAGE, id::SMITHY];
        assert_eq!(points(&five, &[id::COPPER, id::VILLAGE]), 10);
    }
}
