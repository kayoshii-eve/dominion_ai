//! A Landmark. At game end, a point for each card a player has from an empty Supply pile, Victory
//! cards apart (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct Tower;

impl Behavior for Tower {
    const ID: CardId = id::TOWER;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let mut points = 0;
    s.each_owned(p, &mut |k, types, n| {
        if !types.has(Types::VICTORY) && s.from_empty_pile(k) {
            points += i16::from(n);
        }
    });
    points
}

frames!(Tower => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn game(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Tower"], &[]);
        g.arrange(P0, hand, &[], &[], &[]);
        g
    }

    /// Empties the Supply pile of `c`.
    fn empty(g: &mut Game, c: CardId) {
        let left = g.count(Loc::Supply, c);
        g.drain(c, left);
    }

    /// A point a card from an empty Supply pile, from the last card of the pile on.
    #[test]
    fn a_point_for_each_card_of_an_empty_pile() {
        let hand = [id::VILLAGE, id::VILLAGE, id::SILVER, id::CURSE, id::COPPER];
        let mut g = game(&["Village"], &hand);
        let left = g.count(Loc::Supply, id::VILLAGE);
        g.drain(id::VILLAGE, left - 1);
        assert_eq!(g.landmark_vp()[0], 0, "one Village is left");
        g.drain(id::VILLAGE, 1);
        assert_eq!(g.landmark_vp()[0], 2);
        empty(&mut g, id::CURSE);
        empty(&mut g, id::SILVER);
        assert_eq!(g.landmark_vp()[0], 4, "a Curse and a Treasure count too");
    }

    /// No card of a Victory pile counts, a second type or not.
    #[test]
    fn victory_piles_never_count() {
        let hand = [id::ESTATE, id::PROVINCE, id::NOBLES, id::HAREM, id::MILL];
        let mut g = game(&["Nobles", "Harem", "Mill"], &hand);
        for c in hand {
            empty(&mut g, c);
        }
        assert_eq!(g.landmark_vp()[0], 0);
    }

    /// Pooka's Heirloom comes from no pile of the Supply.
    #[test]
    fn an_heirloom_has_no_supply_pile() {
        let mut g = Game::traits(&["Pooka"], &["Tower"], &[]);
        g.arrange(P0, &[], &[], &[], &[]);
        let k = g.slot(id::CURSED_GOLD);
        assert_eq!(g.count(Loc::Supply, id::CURSED_GOLD), 0);
        assert!(!g.s.from_empty_pile(k));
    }

    /// A Horse's pile lies beside the Supply: emptied, it is no empty Supply pile.
    #[test]
    fn an_empty_pile_beside_the_supply_gives_nothing() {
        let mut g = game(&["Supplies"], &[id::HORSE]);
        empty(&mut g, id::HORSE);
        assert_eq!(g.count(Loc::Supply, id::HORSE), 0);
        assert_eq!(g.landmark_vp()[0], 0);
    }
}
