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

/// P0's turn with `hand` over Coppers, `script` played under every record.
fn played(piles: &[&str], on: &[&str], hand: &[CardId], script: &[Choice]) -> Game {
    let mut g = game(piles, on);
    g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
    stepped(g, script)
}

/// Practice plays an Underling twice: a card, an Action and a Favor each, and the third Favor in all
/// is there when Circle of Witches is offered after the second play, not after the first.
#[test]
fn practice_plays_an_underling_twice_for_circle_of_witches() {
    let hand = [id::UNDERLING, id::SILVER, id::SILVER];
    let script = [Choice::Stop, card(id::SILVER), card(id::SILVER), card(id::PRACTICE)];
    let to_play = [&script[..], &[card(id::UNDERLING)]].concat();
    let build = |rest: &[Choice]| {
        let mut g = game(&["Underling", "Village"], &["Practice", "Circle of Witches"]);
        g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
        g.set_buys(2);
        stepped(g, &[&to_play[..], rest].concat())
    };
    let g = build(&[]);
    assert_eq!((g.favors()[0], g.size(Loc::Hand(P0))), (3, 2), "both plays are done");
    assert!(g.legal().contains(&card(id::CIRCLE_OF_WITCHES)), "{:?}", g.legal());
    let g = build(&[card(id::CIRCLE_OF_WITCHES)]);
    assert_eq!((g.favors()[0], g.count(Loc::Discard(P1), id::CURSE)), (0, 1));
}

/// Practice plays a Tracker twice, and each play offers the card gained later to the deck.
#[test]
fn practice_plays_a_tracker_twice() {
    let mut g = game(&["Tracker", "Village"], &["Practice"]);
    g.set_boons(&[id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT], &[]);
    g.arrange(P0, &[id::TRACKER, id::GOLD], &[id::COPPER; 8], &[], &[]);
    g.set_buys(2);
    let tracker = card(id::TRACKER);
    let bought = [Choice::Stop, card(id::GOLD), card(id::PRACTICE), tracker, card(id::SILVER)];
    // A coin a play, and a coin of each of the two Boons.
    let g = stepped(g, &[&bought[..], &[NO, YES]].concat());
    assert_eq!((g.count(Loc::Deck(P0), id::SILVER), g.coins()), (1, 1));
}

/// Change gains to the hand a card that says so, and its Debt is still the difference in coins.
#[test]
fn change_gains_a_ghost_town_to_the_hand() {
    let hand = [id::CHANGE, id::ESTATE, id::VILLAGE];
    let script = [id::CHANGE, id::ESTATE, id::GHOST_TOWN].map(card);
    let g = played(&["Change", "Ghost Town", "Village"], &[], &hand, &script);
    assert_eq!((g.count(Loc::Hand(P0), id::GHOST_TOWN), g.debt(P0)), (1, 1));
}

/// Credit offers no Night card that is neither an Action nor a Treasure; the card it gains goes onto
/// the deck for a Favor or for Travelling Fair, and the Debt is its cost all the same.
#[test]
fn a_card_of_credit_goes_onto_the_deck() {
    let piles = ["Ghost Town", "Village", "Underling"];
    let on = ["Credit", "Travelling Fair", "Trappers' Lodge"];
    let hand = [id::GOLD, id::GOLD];
    let fair = card(id::TRAVELLING_FAIR);
    let bought = [card(id::GOLD), card(id::GOLD), fair, card(id::CREDIT)];
    let g = played(&piles, &on, &hand, &bought);
    assert!(!g.legal().contains(&card(id::GHOST_TOWN)) && g.legal().contains(&card(id::VILLAGE)));
    let paths: [(&[Choice], u16); 2] = [(&[fair, YES], 1), (&[card(LODGE)], 0)];
    for (answers, favors) in paths {
        let g = played(&piles, &on, &hand, &[&bought[..], &[card(id::VILLAGE)], answers].concat());
        assert_eq!((g.count(Loc::Deck(P0), id::VILLAGE), g.debt(P0), g.favors()[0]), (1, 3, favors), "{answers:?}");
    }
}

/// A gain that Galleria and Groundskeeper hear, and that Trappers' Lodge moves: the Buy and the token
/// come whichever acts first.
#[test]
fn trappers_lodge_beside_galleria_and_groundskeeper() {
    let piles = ["Galleria", "Groundskeeper", "Mill", "Underling"];
    // Groundskeeper draws a Copper.
    let hand = [id::GROUNDSKEEPER, id::GALLERIA];
    let bought = [card(id::GROUNDSKEEPER), card(id::GALLERIA), card(id::COPPER), card(id::MILL)];
    let [keeper, galleria, lodge] = [id::GROUNDSKEEPER, id::GALLERIA, LODGE].map(card);
    // One that is left alone and may not be declined runs by itself.
    for order in [&[keeper, galleria, lodge][..], &[lodge, galleria], &[galleria, lodge]] {
        let g = played(&piles, &["Trappers' Lodge"], &hand, &[&bought[..], order].concat());
        assert_eq!((g.count(Loc::Deck(P0), id::MILL), g.buys(), g.vp_tokens()[0]), (1, 1, 1), "{order:?}");
    }
}

/// Snake Witch goes back to its pile, and the player who gains the Curse may pay a Favor to put it
/// onto the deck in the other's turn.
#[test]
fn the_curse_of_a_snake_witch_goes_onto_the_deck() {
    let hand = [id::SNAKE_WITCH, id::ESTATE];
    let mut g = game(&["Snake Witch", "Underling"], &["Trappers' Lodge"]);
    g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
    let g = stepped(g, &[card(id::SNAKE_WITCH), NO, card(LODGE)]);
    let witches = g.count(Loc::Supply, id::SNAKE_WITCH);
    assert_eq!((witches, g.count(Loc::Deck(P1), id::CURSE), g.favors()), (10, 1, [1, 0]), "the pile has ten again");
}

/// Ghost Town and Cave Dwellers at the start of a turn, in either order: Ghost Town's card can be the
/// one discarded only when it was drawn first.
#[test]
fn ghost_town_beside_cave_dwellers_at_the_start_of_a_turn() {
    let [town, cave] = [id::GHOST_TOWN, id::CAVE_DWELLERS].map(card);
    for (first, both) in [(town, true), (cave, false)] {
        let mut g = game(&["Ghost Town", "Underling"], &["Cave Dwellers"]);
        // The Favor of the start is kept in the first turn.
        g.step(Choice::Stop);
        g.arrange(P0, &[id::GHOST_TOWN, id::GHOST_TOWN], &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::GHOST_TOWN);
        g.step(Choice::Stop);
        g.arrange(P0, &[id::ESTATE], &[id::DUCHY, id::GOLD, id::COPPER], &[], &[]);
        while g.turn().0 != P0 {
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        assert!([town, cave].iter().all(|c| g.legal().contains(c)), "{:?}", g.legal());
        g.step(first);
        if both {
            g.step(cave);
        }
        assert_eq!(g.legal().contains(&card(id::DUCHY)), both, "{:?}", g.legal());
    }
}

/// The one card of the hand is kept with nothing in play, so Clean-up discards nothing before the draw,
/// which the -1 Card token makes one card shorter.
#[test]
fn a_kept_hand_is_drawn_beside_with_the_minus_card_token() {
    let mut g = game(&["Underling", "Relic"], &["Coastal Haven"]);
    g.arrange(P0, &[id::ESTATE], &[id::COPPER; 8], &[], &[]);
    g.set_tokens(P0, 0, 0, crate::state::Tokens::MINUS_CARD);
    // The Favor taken up buys the one card there is.
    let g = stepped(g, &[Choice::Stop, card(id::COASTAL_HAVEN)]);
    assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.tokens(P0).2), (P1, 5, 0));
}

/// A Way of the Rat that copies a card of four gives Galleria's Buy, in the window of that gain.
#[test]
fn galleria_hears_the_copy_of_a_way() {
    let hand = [id::GALLERIA, id::SMITHY, id::SMITHY, id::COPPER];
    let mut g = game(&["Galleria", "Smithy"], &["Way of the Rat"]);
    g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
    g.set_actions(3);
    let rat = card(id::WAY_OF_THE_RAT);
    let g = stepped(g, &[card(id::GALLERIA), Choice::Stop, card(id::SMITHY), rat, card(id::COPPER)]);
    assert_eq!((g.count(Loc::Discard(P0), id::SMITHY), g.buys()), (1, 2));
}
