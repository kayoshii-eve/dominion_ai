//! A Landmark. At game end, a player with 10 Coppers or more gets 15 points (Dominion-Empires-Rules p.13).

use crate::card::prelude::*;

pub(crate) struct Fountain;

impl Behavior for Fountain {
    const ID: CardId = id::FOUNTAIN;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    match s.owned_named(p, id::COPPER) {
        10.. => 15,
        _ => 0,
    }
}

frames!(Fountain => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Fountain with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Village"], &["Fountain"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    /// 15 points from the tenth Copper on, however many more.
    #[test]
    fn fifteen_points_from_ten_coppers() {
        assert_eq!(points(&[id::COPPER; 5], &[id::COPPER; 4]), 0);
        assert_eq!(points(&[id::COPPER; 5], &[id::COPPER; 5]), 15);
        assert_eq!(points(&[id::COPPER; 5], &[id::COPPER; 25]), 15);
    }
}
