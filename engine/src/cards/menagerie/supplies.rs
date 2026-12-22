//! A coin, and a Horse onto the deck (Dominion-Menagerie-Rules p.10). "Play all Treasures" leaves
//! it in hand: a gain can be reacted to (Q-0006).

use crate::card::prelude::*;

use super::horse;

pub(crate) struct Supplies;

impl Behavior for Supplies {
    const ID: CardId = id::SUPPLIES;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

fn play(h: Hook<'_, Supplies>, me: Me) {
    let pile = horse::pile(h.state());
    let mut p = h.plan();
    p.add_coins(1);
    p.gain(me.owner(), pile, GainTo::DeckTop);
}

frames!(Supplies => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Supplies", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// Menagerie p.10: a coin, and a Horse on the deck, which both know.
    #[test]
    fn a_coin_and_a_horse_on_the_deck() {
        let mut g = ready(&[id::SUPPLIES, id::COPPER], &[id::GOLD]);
        g.play(id::SUPPLIES);
        assert_eq!((g.coins(), g.size(Loc::Deck(P0)), g.count(Loc::Supply, id::HORSE)), (1, 2, 29));
        assert_eq!((g.count(Loc::Deck(P0), id::HORSE), g.seen(P1, Loc::Deck(P0), id::HORSE)), (1, 1));
        assert_eq!(g.known(P1, Loc::Deck(P0)), 1);
    }

    /// With the pile empty it gives the coin alone; with no deck the Horse is the deck.
    #[test]
    fn with_the_pile_or_the_deck_empty() {
        let mut g = ready(&[id::SUPPLIES, id::COPPER], &[]);
        g.drain(id::HORSE, 30);
        g.play(id::SUPPLIES);
        assert_eq!((g.coins(), g.size(Loc::Deck(P0))), (1, 0));

        let mut g = ready(&[id::SUPPLIES, id::COPPER], &[]);
        g.play(id::SUPPLIES);
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Deck(P0), id::HORSE)), (1, 1));
    }

    /// Q-0006: playing all Treasures leaves it in hand.
    #[test]
    fn play_all_leaves_it_in_hand() {
        let mut g = ready(&[id::SUPPLIES, id::COPPER, id::COPPER], &[]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::SUPPLIES), g.count(Loc::Supply, id::HORSE)), (2, 1, 30));
    }

    /// DomPlunder p.8: on the Reckless pile it is followed twice.
    #[test]
    fn under_reckless() {
        let mut g = Game::traits(&PILES, &["Reckless"], &[("Reckless", "Supplies")]);
        g.arrange(P0, &[id::SUPPLIES, id::COPPER], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::SUPPLIES);
        assert_eq!((g.coins(), g.count(Loc::Deck(P0), id::HORSE)), (2, 2));
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the possessor gains the Horse, to the
    /// discard pile.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION, id::COPPER], &[id::COPPER; 6]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::SUPPLIES, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.until(P1, Phase::Treasure);
        g.play(id::SUPPLIES);
        assert_eq!((g.count(Loc::Discard(P0), id::HORSE), g.count(Loc::Deck(P1), id::HORSE)), (1, 0));
        assert_eq!(g.coins(), 1);
    }
}
