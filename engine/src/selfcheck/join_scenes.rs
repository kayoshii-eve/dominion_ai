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

/// The top card of the pile that `c` names or lies in.
fn top_of(g: &Game, c: CardId) -> CardId {
    g.s.observe(P0).pile(c)[0]
}

/// Practice plays a Knight twice. The first attack trashes a Knight and the one played with it; the
/// second play still gives its Actions and attacks, and has nothing left to trash on its own side.
#[test]
fn practice_plays_a_knight_twice() {
    let mut g = game(&["Dame Anna", "Village"], &["Practice"]);
    g.arrange(P0, &[id::DAME_MOLLY, id::SILVER, id::SILVER], &[id::COPPER; 8], &[], &[]);
    let deck = [id::SIR_VANDER, id::COPPER, id::SILVER, id::ESTATE, id::COPPER, id::COPPER];
    g.arrange(P1, &[], &deck, &[], &[]);
    g.set_buys(2);
    let script = [Choice::Stop, card(id::SILVER), card(id::SILVER), card(id::PRACTICE), card(id::DAME_MOLLY)];
    let trash = g.count(Loc::Trash, id::SILVER);
    let g = stepped(g, &script);
    let trashed = [id::DAME_MOLLY, id::SIR_VANDER, id::SILVER].map(|c| g.count(Loc::Trash, c));
    assert_eq!((trashed, g.actions()), ([1, 1, trash + 1], 5));
    let lost = [id::GOLD, id::COPPER, id::ESTATE].map(|c| g.count(Loc::Discard(P1), c));
    assert_eq!(lost, [1, 1, 1], "Sir Vander's Gold and the cards shown beside those trashed");
}

/// Change gains the Knight on top of the pile and no other, for the difference to that card's cost.
#[test]
fn change_gains_the_knight_on_top() {
    for (knight, debt) in [(id::SIR_MARTIN, 2), (id::SIR_DESTRY, 3)] {
        let mut g = game(&["Dame Anna", "Change", "Village"], &[]);
        g.arrange(P0, &[id::CHANGE, id::ESTATE, id::VILLAGE], &[id::COPPER; 8], &[], &[]);
        g.show_on_pile(knight);
        let g = stepped(g, &[id::CHANGE, id::ESTATE, knight].map(card));
        assert_eq!((g.count(Loc::Discard(P0), knight), g.debt(P0)), (1, debt), "{}", knight.name());
        assert_ne!(top_of(&g, id::DAME_ANNA), knight);
    }
    let mut g = game(&["Dame Anna", "Change", "Village"], &[]);
    g.arrange(P0, &[id::CHANGE, id::ESTATE, id::VILLAGE], &[id::COPPER; 8], &[], &[]);
    g.show_on_pile(id::SIR_MARTIN);
    let g = stepped(g, &[id::CHANGE, id::ESTATE].map(card));
    let knights = [id::DAME_ANNA, id::SIR_DESTRY, id::SIR_VANDER].map(card);
    assert!(knights.iter().all(|c| !g.legal().contains(c)), "{:?}", g.legal());
}

/// A Cultist that Change trashes draws its three cards before the dearer card is gained.
#[test]
fn a_cultist_trashed_by_change_draws_first() {
    let mut g = game(&["Cultist", "Change", "Village"], &[]);
    g.arrange(P0, &[id::CHANGE, id::CULTIST, id::VILLAGE], &[id::SILVER; 8], &[], &[]);
    let g = stepped(g, &[id::CHANGE, id::CULTIST].map(card));
    assert!(g.legal().contains(&card(id::GOLD)), "{:?} {:?}", g.asks(), g.legal());
    assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.debt(P0)), (3, 0));
    let mut g = g;
    g.step(card(id::GOLD));
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.debt(P0)), (1, 1));
}

/// Ruins of two kinds are cards of two names for Snake Witch, two of one kind are not; going back to
/// its pile it leaves the Ruins as they lie.
#[test]
fn snake_witch_counts_ruins_by_their_names() {
    let [mine, village] = [id::ABANDONED_MINE, id::RUINED_VILLAGE];
    for (hand, may) in [([id::SNAKE_WITCH, mine, village], true), ([id::SNAKE_WITCH, mine, mine], false)] {
        let mut g = game(&["Snake Witch", "Cultist"], &[]);
        g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
        let ruins = top_of(&g, id::SURVIVORS);
        let script = [card(id::SNAKE_WITCH), NO];
        let g = stepped(g, &script[..1 + usize::from(may)]);
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), u8::from(may));
        assert_eq!(g.count(Loc::Supply, id::SNAKE_WITCH), 9 + u8::from(may));
        assert_eq!(top_of(&g, id::SURVIVORS), ruins);
    }
}

/// Credit takes the Ruins on top, an Action for nothing, and gives no Debt for it.
#[test]
fn credit_takes_the_ruins_on_top_without_debt() {
    let mut g = game(&["Cultist", "Village"], &["Credit"]);
    g.arrange(P0, &[id::SILVER], &[id::COPPER; 8], &[], &[]);
    g.set_buys(2);
    let up = top_of(&g, id::SURVIVORS);
    let g = stepped(g, &[id::SILVER, id::CREDIT, up].map(card));
    assert_eq!((g.count(Loc::Discard(P0), up), g.debt(P0)), (1, 0));
}

/// The player who gains the Ruins may put them onto the deck for a Favor, once the next lie open.
#[test]
fn the_ruins_of_a_cultist_go_onto_the_deck() {
    let mut g = game(&["Cultist", "Underling"], &["Trappers' Lodge"]);
    g.arrange(P0, &[id::CULTIST, id::CULTIST], &[id::COPPER; 8], &[], &[]);
    let up = top_of(&g, id::SURVIVORS);
    let g = stepped(g, &[card(id::CULTIST), card(LODGE), card(id::CULTIST)]);
    assert_eq!((g.s.known_top(P1, 0).map(|k| g.s.id(k)), g.favors()), (Some(up), [1, 0]));
    assert_eq!(g.size(Loc::Discard(P1)), 1, "with no Favor left the second goes to the discard pile");
}

/// A Knight bought under a Tracker goes onto the deck, and the next one lies open meanwhile.
#[test]
fn a_tracker_puts_a_bought_knight_onto_the_deck() {
    let mut g = game(&["Tracker", "Dame Anna"], &[]);
    g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
    g.arrange(P0, &[id::TRACKER, id::GOLD, id::GOLD], &[id::COPPER; 8], &[], &[]);
    g.set_buys(2);
    g.show_on_pile(id::SIR_DESTRY);
    let g = stepped(g, &[&[id::TRACKER, id::GOLD, id::GOLD, id::SIR_DESTRY].map(card)[..], &[YES]].concat());
    assert_eq!(g.count(Loc::Deck(P0), id::SIR_DESTRY), 1);
    assert_ne!(top_of(&g, id::DAME_ANNA), id::SIR_DESTRY);
}

/// Galleria hears the one Knight that costs four, Groundskeeper the one that is a Victory card.
#[test]
fn galleria_and_groundskeeper_hear_a_knight_by_its_own_cost_and_type() {
    let gained = [(id::SIR_MARTIN, 2, 0), (id::DAME_JOSEPHINE, 1, 1), (id::SIR_DESTRY, 1, 0)];
    for (knight, buys, tokens) in gained {
        let mut g = game(&["Galleria", "Groundskeeper", "Dame Anna"], &[]);
        // Groundskeeper draws the Gold.
        g.arrange(P0, &[id::GROUNDSKEEPER, id::GALLERIA], &[id::GOLD, id::COPPER, id::COPPER], &[], &[]);
        g.set_buys(2);
        g.show_on_pile(knight);
        let g = stepped(g, &[id::GROUNDSKEEPER, id::GALLERIA, id::GOLD, knight].map(card));
        assert_eq!((g.buys(), g.vp_tokens()[0]), (buys, tokens), "{}", knight.name());
    }
}
