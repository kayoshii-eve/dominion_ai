//! Ten points. The game ends when its pile is empty too (`turn::end_turn`; Prosperity-2022 p.2).

use crate::card::prelude::*;

pub(crate) struct Colony;

impl Behavior for Colony {
    const ID: CardId = id::COLONY;
    const SCORE: Option<ScoreFn> = Some(|_, _| 10);
}

frames!(Colony => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    fn game() -> Game {
        let k = Kingdom::from_names(&["Village", "City"], &[]).and_then(Kingdom::with_colony).expect("runs");
        Game::of(k, Rules::default(), 17)
    }

    /// Prosperity-2022 p.2: 8 cards of ten points; the game ends at the end of the turn that empties
    /// the pile, with Provinces left.
    #[test]
    fn the_game_ends_with_its_pile() {
        let mut g = game();
        g.drain(id::COLONY, 7);
        g.buy_phase(P0, &[id::PLATINUM, id::PLATINUM, id::COPPER]);
        g.step(card(id::COLONY));
        g.next_turn();
        let over = g.s.status().over().expect("the last Colony is gone");
        assert_eq!((over.vp[0], g.count(Loc::Supply, id::PROVINCE)), (10, 8));
    }

    /// With a Colony left the game goes on, and it still ends with the Provinces.
    #[test]
    fn a_colony_left_or_no_province_left() {
        for (gone, n, over) in [(id::COLONY, 7, false), (id::PROVINCE, 8, true)] {
            let mut g = game();
            g.drain(gone, n);
            g.buy_phase(P0, &[id::COPPER]);
            while g.s.status().over().is_none() && g.turn().0 == P0 {
                g.step(Choice::Stop);
            }
            assert_eq!(g.s.status().over().is_some(), over, "{}", gone.name());
        }
    }

    /// The same page: Platinum's and Colony's piles are Supply piles, counted when they are empty.
    #[test]
    fn both_piles_count_among_the_empty_ones() {
        let mut g = game();
        g.drain(id::PLATINUM, 12);
        assert_eq!(g.s.empty_supply_piles(), 1);
        g.drain(id::COLONY, 8);
        assert_eq!(g.s.empty_supply_piles(), 2);
    }
}
