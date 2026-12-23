//! At game end, two points for each full five differently named cards its owner has, wherever
//! they are (CornucopiaGuilds-2024 p.4).

use crate::card::prelude::*;

pub(crate) struct Fairgrounds;

impl Behavior for Fairgrounds {
    const ID: CardId = id::FAIRGROUNDS;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    (s.owned_names(p) / 5 * 2) as i16
}

frames!(Fairgrounds => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Player 0's points with `hand` and `rest` as all the cards.
    fn points(hand: &[CardId], rest: &[CardId]) -> i16 {
        let mut g = Game::new(&["Fairgrounds", "Village", "Smithy", "Moat"]);
        g.arrange(P0, hand, &[], rest, &[]);
        g.vp()[0]
    }

    const FIVE: [CardId; 5] = [id::FAIRGROUNDS, id::COPPER, id::SILVER, id::GOLD, id::VILLAGE];

    /// CornucopiaGuilds-2024 p.4: two points a full five names, for each copy.
    #[test]
    fn two_points_for_each_full_five_names() {
        assert_eq!(points(&FIVE[..4], &[id::COPPER; 9]), 0);
        assert_eq!(points(&FIVE, &[]), 2);
        assert_eq!(points(&FIVE, &[id::FAIRGROUNDS]), 4);
        let nine = [&FIVE[..], &[id::SMITHY, id::MOAT, id::ESTATE, id::CURSE]].concat();
        assert_eq!(points(&nine, &[]), 2 + 1 - 1);
        assert_eq!(points(&nine, &[id::DUCHY]), 4 + 1 - 1 + 3);
    }

    /// Cards in the discard pile, in play and on the Tavern mat are the player's cards too.
    #[test]
    fn counts_every_zone() {
        let mut g = Game::new(&["Fairgrounds", "Village", "Royal Carriage"]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::VILLAGE, id::FAIRGROUNDS], &[id::COPPER], &[], &[id::SILVER]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!(g.vp()[0], 2);
    }
}
