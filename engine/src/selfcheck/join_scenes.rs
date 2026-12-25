//! Scenes in which cards of units built apart meet, written from `docs/rules/` and played under every
//! record of the self-check.

use super::kit::*;
use super::tests::stepped;
use crate::setup::Kingdom;

const LODGE: CardId = id::TRAPPERS_LODGE;
const YES: Choice = Choice::Mode(1);
const NO: Choice = Choice::Mode(0);

fn game(piles: &[&str], on: &[&str]) -> Game {
    Game::of(Kingdom::from_names(piles, on).expect("cards the loop runs"), Rules::default(), 17)
}

/// A card gained to the hand goes from there onto the deck for a Favor, and the hand that Way of the
/// Rat must leave follows it.
#[test]
fn trappers_lodge_takes_a_card_out_of_the_hand_of_a_way() {
    for to_hand in super::GAINED_TO_HAND {
        for (last, at) in [(card(LODGE), Loc::Deck(P0)), (Choice::Stop, Loc::Hand(P0))] {
            let mut g = game(&["Border Village", to_hand.name(), "Underling"], &["Way of the Rat", "Trappers' Lodge"]);
            // The second Border Village keeps the turn from ending.
            let hand = [id::BORDER_VILLAGE, id::BORDER_VILLAGE, id::COPPER];
            g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
            g.set_actions(2);
            let copy = [id::BORDER_VILLAGE, id::WAY_OF_THE_RAT, id::COPPER].map(card);
            // The Border Village it copies is gained first, and asks too.
            let script = [&copy[..], &[card(id::BORDER_VILLAGE), card(to_hand), last]].concat();
            let g = stepped(g, &script);
            assert_eq!(g.count(at, to_hand), 1, "{} {last:?}", to_hand.name());
        }
    }
}

/// A Lost City gained under a Tracker and Trappers' Lodge: whichever puts it onto the deck, the other
/// has nothing left to move, and the other player draws once.
#[test]
fn a_lost_city_goes_onto_the_deck_once() {
    let tracker = card(id::TRACKER);
    let paths: [(&[Choice], Loc, u16); 4] = [
        (&[tracker, YES], Loc::Deck(P0), 1),
        (&[card(LODGE)], Loc::Deck(P0), 0),
        (&[tracker, NO, card(LODGE)], Loc::Deck(P0), 0),
        (&[tracker, NO, card(id::LOST_CITY), Choice::Stop], Loc::Discard(P0), 1),
    ];
    for (answers, at, favors) in paths {
        let mut g = game(&["Tracker", "Lost City", "Underling"], &["Trappers' Lodge"]);
        g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
        g.arrange(P0, &[id::TRACKER, id::GOLD, id::GOLD], &[id::COPPER; 8], &[], &[]);
        g.set_buys(2);
        let hand = g.size(Loc::Hand(P1));
        let bought = [id::TRACKER, id::GOLD, id::GOLD, id::LOST_CITY].map(card);
        let g = stepped(g, &[&bought[..], answers].concat());
        assert_eq!((g.count(at, id::LOST_CITY), g.size(Loc::Hand(P1)), g.favors()[0]), (1, hand + 1, favors));
        assert!(matches!(g.asks(), Some((P0, Asker::Turn(_), 0))), "{answers:?}: {:?}", g.asks());
    }
}
