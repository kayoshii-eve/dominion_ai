//! A Landmark. At game end, for each differently named Treasure a player has, 5 points if they have more copies
//! of it than the other player, or as many (Dominion-Empires-Rules p.13).

use crate::card::prelude::*;

pub(crate) struct Keep;

impl Behavior for Keep {
    const ID: CardId = id::KEEP;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let mut points = 0;
    s.each_owned(p, &mut |k, types, n| {
        if types.has(Types::TREASURE) && u16::from(n) >= s.owned_of(p.other(), k) {
            points += 5;
        }
    });
    points
}

frames!(Keep => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points from Keep with `hand` and `rest` as all its cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::traits(&["Harem", "Village"], &["Keep"], &[]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.landmark_vp()[0]
    }

    /// The other player keeps the starting seven Coppers: more than them or as many scores, fewer
    /// does not, and a Treasure a player has none of never does.
    #[test]
    fn five_points_for_each_treasure_a_player_has_most_of() {
        let game = |mine: &[CardId], theirs: &[CardId]| {
            let mut g = Game::traits(&["Harem"], &["Keep"], &[]);
            g.arrange(P0, mine, &[], &[], &[]);
            g.arrange(P1, theirs, &[], &[], &[]);
            g.landmark_vp()
        };
        assert_eq!(game(&[id::COPPER; 3], &[id::COPPER; 4]), [0, 5]);
        assert_eq!(game(&[id::COPPER; 4], &[id::COPPER; 4]), [5, 5], "a tie scores for both");
        assert_eq!(game(&[id::COPPER, id::SILVER], &[id::GOLD]), [10, 5]);
        assert_eq!(game(&[id::ESTATE], &[id::ESTATE]), [0, 0], "no Treasure");
    }

    /// A card with two types is a Treasure too.
    #[test]
    fn a_treasure_that_is_also_a_victory_card_counts() {
        assert_eq!(points(&[id::HAREM, id::VILLAGE], &[]), 5);
    }
}
