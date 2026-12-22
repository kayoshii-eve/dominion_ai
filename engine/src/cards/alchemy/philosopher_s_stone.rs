//! A Treasure worth a coin for each five cards in its player's deck and discard pile, rounded
//! down, counted as it is played (Dominion-Alchemy-Rules p.4). The player looks through the
//! discard pile while counting (Q-0071); the deck keeps its order.

use crate::card::prelude::*;

pub(crate) struct PhilosophersStone;

impl Behavior for PhilosophersStone {
    const ID: CardId = id::PHILOSOPHERS_STONE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// What it is worth depends on the order of the Treasures (Cursed Gold gains a Curse).
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, PhilosophersStone>, me: Me) {
    let owner = me.owner();
    let s = h.state();
    let coins = (s.size(Loc::Deck(owner)) + s.size(Loc::Discard(owner))) / 5;
    let mut p = h.plan();
    p.look_discard(owner);
    p.add_coins(u8::try_from(coins).unwrap_or(u8::MAX));
}

frames!(PhilosophersStone => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const STONE: CardId = id::PHILOSOPHERS_STONE;
    const PILES: [&str; 2] = ["Philosopher's Stone", "Pooka"];

    /// P0 at its Treasure decision with `hand`, a deck of `deck` cards and a discard pile of
    /// `discard` cards.
    fn ready(piles: &[&str], hand: &[CardId], deck: usize, discard: usize) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &vec![id::COPPER; deck], &[], &vec![id::SILVER; discard]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// Five cards of deck and discard pile a coin, rounded down; the hand is not counted, and
    /// an empty deck leaves the discard pile.
    #[test]
    fn a_coin_for_each_five_cards_of_deck_and_discard() {
        for (deck, discard, coins) in [(0, 0, 0), (4, 0, 0), (2, 3, 1), (0, 10, 2), (9, 5, 2), (10, 5, 3)] {
            let mut g = ready(&PILES, &[STONE, id::ESTATE, id::ESTATE], deck, discard);
            g.step(card(STONE));
            assert_eq!(g.coins(), coins, "{deck} + {discard}");
            assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (deck as u16, discard as u16));
        }
    }

    /// Each Stone counts; "play all" leaves it in hand.
    #[test]
    fn two_stones_each_count_and_play_all_leaves_them() {
        let mut g = ready(&PILES, &[STONE, STONE, id::COPPER], 6, 4);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), STONE)), (1, 2));
        g.step(card(STONE));
        g.step(card(STONE));
        assert_eq!(g.coins(), 5);
    }

    /// Cursed Gold played first gains a Curse, which the Stone then counts: nine cards are one
    /// coin, ten are two.
    #[test]
    fn a_curse_from_cursed_gold_is_counted_after_it() {
        let mut g = ready(&PILES, &[id::CURSED_GOLD, STONE], 9, 0);
        g.step(card(id::CURSED_GOLD));
        g.step(card(STONE));
        assert_eq!(g.coins(), 3 + 2);
    }

    /// Reckless follows the instructions twice.
    #[test]
    fn with_reckless_it_counts_twice() {
        let mut g = Game::traits(&["Philosopher's Stone"], &["Reckless"], &[("Reckless", "Philosopher's Stone")]);
        g.arrange(P0, &[STONE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(STONE));
        assert_eq!(g.coins(), 4);
    }

    /// The owner looks through the discard pile; the other player learns nothing of it.
    #[test]
    fn the_owner_sees_the_discard_pile_and_the_other_player_does_not() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[STONE], &[id::COPPER; 5], &[], &[id::GOLD, id::DUCHY, id::ESTATE]);
        g.hide_discard(P0);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(STONE));
        assert_eq!((g.seen(P0, Loc::Discard(P0), id::GOLD), g.known(P0, Loc::Discard(P0))), (1, 3));
        assert_eq!(g.known(P1, Loc::Discard(P0)), 1, "the top card alone");
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the possessor looks through the pile
    /// too, and the coins are the turn's, which the possessor spends.
    #[test]
    fn in_a_possessed_turn_the_possessor_sees_the_pile() {
        let mut g = Game::new(&["Philosopher's Stone", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[STONE], &[id::COPPER; 7], &[], &[id::GOLD, id::DUCHY, id::ESTATE]);
        g.hide_discard(P1);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.step(card(STONE));
        assert_eq!((g.coins(), g.actor()), (2, Some(P0)));
        assert_eq!(g.seen(P0, Loc::Discard(P1), id::GOLD), 1);
    }
}
