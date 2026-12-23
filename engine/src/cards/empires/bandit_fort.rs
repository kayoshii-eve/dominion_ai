//! A Landmark. At game end, each player loses 2 points for each Silver and each Gold they have (Dominion-Empires-Rules
//! p.12).

use crate::card::prelude::*;

pub(crate) struct BanditFort;

impl Behavior for BanditFort {
    const ID: CardId = id::BANDIT_FORT;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let silver_and_gold = s.owned_named(p, id::SILVER) + s.owned_named(p, id::GOLD);
    -2 * silver_and_gold as i16
}

frames!(BanditFort => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Bandit Fort with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Village"], &["Bandit Fort"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    /// Two points less for each Silver and each Gold, and no other card; the score goes below 0.
    #[test]
    fn two_points_less_for_each_silver_and_gold() {
        assert_eq!(points(&[id::COPPER, id::VILLAGE], &[]), 0);
        assert_eq!(points(&[id::SILVER], &[]), -2);
        assert_eq!(points(&[id::SILVER, id::GOLD], &[id::GOLD, id::COPPER]), -6);
        let mut g = Game::traits(&["Village"], &["Bandit Fort"], &[]);
        g.arrange(P0, &[id::GOLD; 3], &[], &[], &[]);
        assert_eq!(g.vp(), [-6, 3], "no Victory card left against three Estates");
    }
}
