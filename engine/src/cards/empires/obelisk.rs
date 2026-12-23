//! A Landmark. At game end, 2 points for each card a player has from the pile chosen at setup,
//! one of the Action Supply piles (Dominion-Empires-Rules p.13): of a split pile, for the cards of
//! both kinds.

use crate::card::prelude::*;

pub(crate) struct Obelisk;

impl Behavior for Obelisk {
    const ID: CardId = id::OBELISK;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    s.obelisk_pile().map_or(0, |pile| 2 * s.owned_of_pile(p, pile) as i16)
}

frames!(Obelisk => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};

    fn kingdom(piles: &[&str]) -> Kingdom {
        Kingdom::from_names(piles, &["Obelisk"]).expect("runs")
    }

    fn chosen(g: &Game) -> Option<CardId> {
        g.s.obelisk_pile().map(|k| g.s.id(k))
    }

    /// Only an Action pile is chosen, each of them in some game, and both players see it.
    #[test]
    fn an_action_pile_is_chosen_at_random_and_is_public() {
        let piles = ["Gardens", "Village", "Harem", "Smithy", "Nobles"];
        let mut seen = Vec::new();
        for seed in 0..60 {
            let g = Game::of(kingdom(&piles), Rules::default(), seed);
            let pile = chosen(&g).expect("three Action piles");
            assert!([id::VILLAGE, id::SMITHY, id::NOBLES].contains(&pile), "{}", pile.name());
            assert_eq!([P0, P1].map(|p| g.s.observe(p).obelisk()), [Some(pile); 2]);
            if !seen.contains(&pile) {
                seen.push(pile);
            }
        }
        assert_eq!(seen.len(), 3);
    }

    /// Two points a card of the pile, wherever it is, and nothing for another card.
    #[test]
    fn two_points_for_each_card_of_the_pile() {
        let mut g = Game::of(kingdom(&["Village", "Gardens"]), Rules::default(), 17);
        assert_eq!(chosen(&g), Some(id::VILLAGE));
        g.arrange(P0, &[id::VILLAGE, id::COPPER], &[id::VILLAGE], &[id::GARDENS], &[id::VILLAGE]);
        assert_eq!(g.landmark_vp(), [6, 0]);
    }

    /// Of a pile of two kinds the cards of both count, though the pile goes by the first alone.
    #[test]
    fn both_kinds_of_a_split_pile_count() {
        let mut g = Game::of(kingdom(&["Settlers", "Gardens"]), Rules::default(), 17);
        assert_eq!(chosen(&g), Some(id::SETTLERS));
        g.arrange(P0, &[id::SETTLERS], &[id::BUSTLING_VILLAGE], &[], &[id::BUSTLING_VILLAGE]);
        g.arrange(P1, &[id::BUSTLING_VILLAGE], &[id::COPPER], &[], &[]);
        assert_eq!(g.landmark_vp(), [6, 2]);
    }

    /// A row of encoding version 5 has no field for the pile.
    #[test]
    fn the_encoding_refuses_obelisk_for_its_pile() {
        let g = Game::of(kingdom(&["Village"]), Rules::default(), 17);
        let refused = crate::encode::check_setup(&g.s.observe(P0));
        let why = "encoding version 5 has no field for Obelisk's pile";
        assert_eq!(refused, Err(SetupError::NotEncoded { card: id::OBELISK, why }));
    }

    /// A kingdom with no Action pile has no Obelisk pile and scores nothing.
    #[test]
    fn without_an_action_pile_nothing_is_chosen() {
        let g = Game::of(kingdom(&["Gardens", "Harem"]), Rules::default(), 17);
        assert_eq!((chosen(&g), g.s.observe(P0).obelisk(), g.landmark_vp()), (None, None, [0, 0]));
        assert_eq!(Game::new(&["Village"]).s.observe(P0).obelisk(), None, "no Obelisk");
    }
}
