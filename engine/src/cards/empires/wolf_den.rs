//! A Landmark. At game end, each player loses 3 points for each card they have exactly one copy of
//! (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct WolfDen;

impl Behavior for WolfDen {
    const ID: CardId = id::WOLF_DEN;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let mut points = 0;
    s.each_owned(p, &mut |_, _, n| {
        if n == 1 {
            points -= 3;
        }
    });
    points
}

frames!(WolfDen => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Wolf Den with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Village"], &["Wolf Den"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    /// Three points less for each name held exactly once, in whatever zone the card is.
    #[test]
    fn three_points_less_for_each_card_held_once() {
        assert_eq!(points(&[id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], &[]), 0);
        assert_eq!(points(&[id::COPPER, id::COPPER, id::ESTATE], &[]), -3);
        assert_eq!(points(&[id::COPPER, id::VILLAGE], &[id::ESTATE]), -9);
        assert_eq!(points(&[id::VILLAGE; 3], &[]), 0);
    }
}
