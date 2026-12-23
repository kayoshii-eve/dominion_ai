//! An Event: with 5 or fewer cards in play, five Horses onto the deck
//! (`docs/rules/cards/menagerie.md`, Stampede). The cards in play count, not the cards played.

use crate::card::prelude::*;

use super::horse;

pub(crate) struct Stampede;

impl Behavior for Stampede {
    const ID: CardId = id::STAMPEDE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

fn buy(h: Hook<'_, Stampede>, buyer: Player) {
    if h.state().size(Loc::InPlay(buyer)) > 5 {
        return;
    }
    let pile = horse::pile(h.state());
    let mut p = h.plan();
    for _ in 0..5 {
        p.gain(buyer, pile, GainTo::DeckTop);
    }
}

frames!(Stampede => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::STAMPEDE);

    fn game() -> Game {
        let mut g = Game::traits(&["Festival", "Possession"], &["Stampede"], &[]);
        g.ask_everything();
        g
    }

    /// Horses on P0's deck, Horses in the pile, and the cards of P0's deck P1 knows.
    fn horses(g: &Game) -> (u8, u8, u16) {
        (g.count(Loc::Deck(P0), id::HORSE), g.count(Loc::Supply, id::HORSE), g.known(P1, Loc::Deck(P0)))
    }

    #[test]
    fn five_horses_onto_the_deck_with_five_cards_in_play() {
        let mut g = game();
        g.buy_phase(P0, &[id::COPPER; 5]);
        g.step(EVENT);
        assert_eq!((horses(&g), g.coins(), g.buys()), ((5, 25, 5), 0, 0));
    }

    #[test]
    fn nothing_with_six_cards_in_play() {
        let mut g = game();
        g.buy_phase(P0, &[id::COPPER; 6]);
        g.step(EVENT);
        assert_eq!((horses(&g), g.coins(), g.buys()), ((0, 30, 0), 1, 0));
    }

    /// A Horse played this turn has left play: five cards are in play, six were played.
    #[test]
    fn the_cards_in_play_count_not_the_cards_played() {
        let mut g = game();
        let hand = [id::HORSE, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::ESTATE; 4], &[], &[]);
        g.action_phase();
        g.play(id::HORSE);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        assert_eq!(g.size(Loc::InPlay(P0)), 5);
        g.step(EVENT);
        assert_eq!(g.count(Loc::Deck(P0), id::HORSE), 5);
    }

    #[test]
    fn with_two_horses_left_both_are_gained() {
        let mut g = game();
        g.buy_phase(P0, &[id::GOLD, id::SILVER]);
        g.drain(id::HORSE, 28);
        g.step(EVENT);
        assert_eq!(horses(&g), (2, 0, 2));
    }

    #[test]
    fn bought_twice() {
        let mut g = game();
        let hand = [id::FESTIVAL, id::GOLD, id::GOLD, id::SILVER];
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        g.step(EVENT);
        assert_eq!((horses(&g), g.coins(), g.buys()), ((10, 20, 10), 0, 0));
    }

    /// Dominion-Alchemy-Rules p.5: the possessor gains them, to the discard pile.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &[id::GOLD, id::SILVER]);
        g.step(EVENT);
        assert_eq!((g.count(Loc::Discard(P0), id::HORSE), g.count(Loc::Deck(P1), id::HORSE)), (5, 0));
    }
}
