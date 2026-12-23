//! A Landmark. At game end, 3 points for each set of a Copper, a Silver and a Gold a player has
//! (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct Palace;

impl Behavior for Palace {
    const ID: CardId = id::PALACE;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let sets = [id::COPPER, id::SILVER, id::GOLD].map(|c| s.owned_named(p, c));
    3 * sets.into_iter().min().expect("three kinds") as i16
}

frames!(Palace => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Palace with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Village"], &["Palace"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    /// The sets are counted by the fewest of the three.
    #[test]
    fn three_points_for_each_set_of_copper_silver_and_gold() {
        assert_eq!(points(&[id::COPPER, id::SILVER], &[id::COPPER; 9]), 0);
        assert_eq!(points(&[id::COPPER, id::SILVER, id::GOLD], &[]), 3);
        assert_eq!(points(&[id::COPPER, id::SILVER, id::GOLD], &[id::SILVER, id::GOLD, id::GOLD]), 3);
        assert_eq!(points(&[id::COPPER, id::SILVER, id::GOLD], &[id::SILVER, id::GOLD, id::COPPER]), 6);
    }
}
