//! A Treasure that makes one Potion to spend this turn instead of coins (Dominion-Alchemy-Rules p.2).

use crate::card::prelude::*;

pub(crate) struct Potion;

impl Behavior for Potion {
    const ID: CardId = id::POTION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Potion>, _me: Me) {
    h.plan().add_potions(1);
}

frames!(Potion => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn potion_ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Possession", "Village"]);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Alchemy-Rules p.2: played, a Potion gives one Potion to spend and no coin.
    #[test]
    fn potion_gives_one_potion_and_no_coin() {
        let mut g = potion_ready(&[id::POTION, id::POTION, id::COPPER, id::ESTATE, id::ESTATE]);
        g.until(P0, Phase::Treasure);
        g.step(card(id::POTION));
        assert_eq!((g.potions(), g.coins()), (1, 0));
        g.step(card(id::POTION));
        assert_eq!((g.potions(), g.coins()), (2, 0));
    }

    /// Q-0006 (the user's decision): "play all" plays Potion, which needs no decision and costs
    /// its owner nothing.
    #[test]
    fn play_all_plays_the_potions() {
        let mut g = potion_ready(&[id::POTION, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE]);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!((g.potions(), g.coins(), g.asks().map(|a| a.1)), (1, 2, Some(Asker::Turn(Phase::Buy))));
    }

    /// Dominion-Alchemy-Rules p.2: Potions not spent this turn do not carry over to the next.
    #[test]
    fn an_unspent_potion_is_gone_at_the_next_turn() {
        let mut g = potion_ready(&[id::POTION, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE]);
        g.until(P0, Phase::Treasure);
        g.step(card(id::POTION));
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!((g.turn().0, g.potions()), (P1, 0));
    }

    /// Dominion-Alchemy-Rules p.2: the Potion pile holds 16 whatever the number of players, is
    /// there only with a card whose cost has a Potion, and costs 4 coins.
    #[test]
    fn the_potion_pile_is_in_the_supply_only_with_a_potion_cost() {
        let g = potion_ready(&[id::SILVER, id::SILVER, id::ESTATE, id::ESTATE, id::ESTATE]);
        assert_eq!(g.count(Loc::Supply, id::POTION), 16);
        let without = Game::new(&["Village"]);
        assert_eq!(without.s.slot_of(id::POTION), None);
        let mut g = g;
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert!(g.legal().contains(&card(id::POTION)), "four coins buy a Potion");
        g.step(card(id::POTION));
        assert_eq!((g.count(Loc::Supply, id::POTION), g.count(Loc::Discard(P0), id::POTION)), (15, 1));
    }

    /// Dominion-Alchemy-Rules p.2, Dominion2nd p.6: an empty Potion pile counts among the three
    /// empty Supply piles that end the game.
    #[test]
    fn an_empty_potion_pile_counts_toward_the_end_of_the_game() {
        let mut g = potion_ready(&[id::COPPER; 5]);
        g.drain(id::POTION, 16);
        g.drain(id::CURSE, 10);
        g.drain(id::VILLAGE, 10);
        assert_eq!(g.s.empty_supply_piles(), 3);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert!(g.s.status().over().is_some());
    }
}
