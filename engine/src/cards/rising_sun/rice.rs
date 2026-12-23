//! A Treasure: one more Buy and a coin for each type among the cards the player has in play
//! (`docs/rules/cards/rising_sun.md`, Rice).

use core::cell::Cell;

use crate::card::prelude::*;

pub(crate) struct Rice;

impl Behavior for Rice {
    const ID: CardId = id::RICE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// The order it is played in changes what it gives.
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Rice>, me: Me) {
    let s = h.state();
    let types = Cell::new(0);
    s.any(Loc::InPlay(me.owner()), &|k| {
        types.set(types.get() | s.types_of(k).0);
        false
    });
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(types.get().count_ones() as u8);
}

frames!(Rice => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 5] = ["Rice", "Village", "Caravan", "Moat", "Possession"];

    fn buy_phase(hand: &[CardId], actions: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        for &c in actions {
            g.play(c);
        }
        g.until(P0, Phase::Treasure);
        g
    }

    #[test]
    fn a_coin_for_each_type_in_play_and_a_buy() {
        let mut g = buy_phase(&[id::RICE], &[]);
        g.play(id::RICE);
        assert_eq!((g.coins(), g.buys()), (1, 2), "Treasure alone");

        let mut g = buy_phase(&[id::VILLAGE, id::CARAVAN, id::COPPER, id::RICE], &[id::VILLAGE, id::CARAVAN]);
        g.play(id::COPPER);
        g.play(id::RICE);
        assert_eq!((g.coins(), g.buys()), (1 + 3, 2), "Action, Duration, Treasure");
    }

    #[test]
    fn the_coins_are_counted_once_and_a_later_card_adds_nothing() {
        let mut g = buy_phase(&[id::MOAT, id::RICE, id::SILVER], &[id::MOAT]);
        g.play(id::RICE);
        let coins = g.coins();
        g.play(id::SILVER);
        assert_eq!((coins, g.coins()), (3, 5), "Action, Reaction, Treasure");
    }

    #[test]
    fn two_rice_each_count() {
        let mut g = buy_phase(&[id::VILLAGE, id::RICE, id::RICE], &[id::VILLAGE]);
        g.play(id::RICE);
        g.play(id::RICE);
        assert_eq!((g.coins(), g.buys()), (4, 3));
    }

    #[test]
    fn an_estate_in_play_brings_its_types() {
        let mut g = Game::traits(&["Rice", "Village"], &["Inheritance"], &[]);
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE, id::RICE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.until(P0, Phase::Treasure);
        g.play(id::RICE);
        assert_eq!(g.coins(), 4, "Victory, Action, Command, Treasure");
    }

    #[test]
    fn it_is_not_one_of_the_play_all_treasures() {
        let mut g = buy_phase(&[id::RICE, id::COPPER], &[]);
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::Hand(P0), id::RICE), g.coins()), (1, 1));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Rice", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::RICE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.play(id::RICE);
        assert_eq!((g.coins(), g.buys()), (1, 2));
    }
}
