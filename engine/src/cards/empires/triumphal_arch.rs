//! A Landmark. At game end, 3 points for each copy of the differently named Action card a player has second
//! most of; with a tie for first, one of the tied is second (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct TriumphalArch;

impl Behavior for TriumphalArch {
    const ID: CardId = id::TRIUMPHAL_ARCH;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let (mut most, mut second) = (0, 0);
    s.each_owned(p, &mut |_, types, n| {
        if types.has(Types::ACTION) {
            (most, second) = (n.max(most), n.min(most).max(second));
        }
    });
    3 * i16::from(second)
}

frames!(TriumphalArch => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Triumphal Arch with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Village", "Smithy", "Market", "Nobles", "Mill"], &["Triumphal Arch"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    /// Three points a copy of the second name; one name alone is nothing, and of two tied for
    /// first one is second.
    #[test]
    fn three_points_for_each_copy_of_the_second_action() {
        let v = [id::VILLAGE; 5];
        let with = |more: &[CardId]| points(&v, more);
        assert_eq!(with(&[id::COPPER; 9]), 0);
        assert_eq!(with(&[id::SMITHY; 2]), 6);
        assert_eq!(with(&[id::SMITHY; 5]), 15);
        assert_eq!(with(&[id::SMITHY, id::MARKET, id::MARKET, id::MARKET]), 9);
        assert_eq!(with(&[id::MARKET, id::MARKET, id::MARKET, id::SMITHY]), 9);
        assert_eq!(points(&[id::SMITHY, id::MARKET, id::MARKET], &v), 6);
    }

    #[test]
    fn cards_with_two_types_are_actions() {
        assert_eq!(points(&[id::NOBLES, id::NOBLES], &[id::MILL, id::MILL, id::MILL]), 6);
    }
}
