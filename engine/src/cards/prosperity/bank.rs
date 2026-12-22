//! A Treasure worth one coin for each Treasure its player has in play when it is played, itself
//! included (Prosperity-2022 p.4). Later Treasures do not change what it gave. Its value depends
//! on the order of play, so "play all" leaves it in hand.

use crate::card::prelude::*;

pub(crate) struct Bank;

impl Behavior for Bank {
    const ID: CardId = id::BANK;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Bank>, me: Me) {
    let treasures = h.state().count_of(Loc::InPlay(me.owner()), Types::TREASURE);
    h.plan().add_coins(treasures.min(u8::MAX.into()) as u8);
}

frames!(Bank => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn ready(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// Prosperity-2022 p.4: itself and every Treasure in play; a second Bank gives one more.
    #[test]
    fn counts_itself_and_the_treasures_in_play() {
        let mut g = ready(&["Bank"], &[id::BANK, id::BANK, id::COPPER, id::SILVER]);
        g.step(card(id::COPPER));
        g.step(card(id::SILVER));
        g.step(card(id::BANK));
        assert_eq!(g.coins(), 1 + 2 + 3);
        g.step(card(id::BANK));
        assert_eq!(g.coins(), 6 + 4);
        let mut g = ready(&["Bank"], &[id::BANK, id::COPPER]);
        g.step(card(id::BANK));
        assert_eq!(g.coins(), 1, "a Treasure played after it does not count for it");
        g.step(card(id::COPPER));
        assert_eq!(g.coins(), 2);
    }

    /// "Play all" plays the Coppers and leaves Bank for after them.
    #[test]
    fn play_all_leaves_it_in_hand() {
        let mut g = ready(&["Bank"], &[id::BANK, id::COPPER, id::COPPER]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::BANK)), (2, 1));
        g.step(card(id::BANK));
        assert_eq!(g.coins(), 5);
    }

    /// A Duration Treasure from the turn before is in play and counts.
    #[test]
    fn counts_a_treasure_that_stayed_from_the_turn_before() {
        let mut g = ready(&["Bank", "Astrolabe"], &[id::ASTROLABE]);
        g.step(card(id::ASTROLABE));
        g.next_turn();
        g.arrange(P0, &[id::BANK], &[], &[], &[]);
        g.next_turn();
        g.until(P0, Phase::Treasure);
        g.step(card(id::BANK));
        assert_eq!(g.coins(), 1 + 2, "Astrolabe's coin, then itself and Astrolabe");
    }

    /// In a possessed turn it counts the possessed player's Treasures.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Bank", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::BANK, id::COPPER], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.step(card(id::COPPER));
        g.step(card(id::BANK));
        assert_eq!(g.coins(), 3);
    }
}
