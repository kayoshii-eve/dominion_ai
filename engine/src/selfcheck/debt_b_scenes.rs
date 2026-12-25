//! Scenes of Litter, Change, Snake Witch, Capital City, Galleria, Groundskeeper, Credit, Asceticism
//! and Practice from their rules (`docs/rules/cards/rising_sun.md`, `allies.md`, `empires.md`), and
//! of the self-check's records beside them.

use super::kit::*;
use std::collections::BTreeSet;

const COPPERS: [CardId; 12] = [id::COPPER; 12];

/// P0 at its Action decision with `hand` over `top`, every decision asked.
fn ready(piles: &[&str], sideways: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = Game::traits(piles, sideways, &[]);
    g.ask_everything();
    g.arrange(P0, hand, top, &[], &[]);
    g.action_phase();
    g
}

/// P0 at its Buy decision holding `held` over `top`, with `coins` more coins and `buys` Buys.
fn buying(piles: &[&str], sideways: &[&str], held: &[CardId], top: &[CardId], coins: u16, buys: u8) -> Game {
    let mut g = ready(piles, sideways, held, top);
    g.until(P0, Phase::Buy);
    g.add_coins(coins);
    g.set_buys(buys);
    g
}

fn asked_by(g: &Game, c: CardId) -> bool {
    g.asks().is_some_and(|a| a.1 == Asker::Card(c))
}

/// The answers of the decision that are neither Stop nor a payment.
fn own(g: &Game) -> Vec<Choice> {
    g.legal().into_iter().filter(|&c| c != Choice::Stop && c != Choice::PAY_DEBT).collect()
}

/// Takes the one answer that does something.
fn yes(g: &mut Game) {
    let own = own(g);
    assert_eq!(own.len(), 1, "{:?} {:?}", g.asks(), g.legal());
    g.step(own[0]);
}

/// Answers the windows that hold one required effect and nothing else.
fn settle(g: &mut Game) {
    while g.asks().is_some_and(|a| matches!(a.1, Asker::Turn(_)) && a.2 == 1) && g.legal().len() == 1 {
        g.step(g.legal()[0]);
    }
}

/// Buys or gains `c`, and lets the effects that listen to it run.
fn take(g: &mut Game, c: CardId) {
    g.step(card(c));
    settle(g);
}

fn names(g: &Game) -> Vec<&'static str> {
    offered(&g.legal()).into_iter().flatten().collect()
}

fn pile(g: &Game, c: CardId) -> u8 {
    g.count(Loc::Supply, c)
}

fn got(g: &Game, p: Player, c: CardId) -> u8 {
    g.count(Loc::Discard(p), c)
}

// Litter

#[test]
fn litter_draws_two_gives_two_actions_and_one_debt_each_play() {
    for &host in Host::of(id::LITTER) {
        let mut g = hosted(host, id::LITTER, &[], &[]);
        host.again(&mut g);
        let n = host.plays();
        assert_eq!((g.debt(P0), g.size(Loc::Hand(P0))), (u32::from(n), 2 * n), "{host:?}");
        assert_eq!(u16::from(g.actions()), 2 * n, "{host:?}");
    }
}

#[test]
fn litter_with_debt_an_empty_deck_or_the_card_token_still_takes_its_debt() {
    let mut g = ready(&["Litter"], &[], &[id::LITTER], &[]);
    g.set_debt(P0, 4);
    g.play(id::LITTER);
    assert_eq!((g.debt(P0), g.size(Loc::Hand(P0)), g.actions()), (5, 0, 2));
    let mut g = ready(&["Litter", "Relic"], &[], &[id::LITTER], &COPPERS);
    g.set_tokens(P0, 0, 0, crate::state::Tokens::MINUS_CARD);
    g.play(id::LITTER);
    assert_eq!((g.debt(P0), g.size(Loc::Hand(P0)), g.actions()), (1, 1, 2));
}

#[test]
fn litter_in_a_possessed_turn_gives_the_possessor_the_debt() {
    let mut g = possessed(&["Litter"], &[id::LITTER], &COPPERS);
    g.play(id::LITTER);
    assert_eq!((g.debt(P0), g.debt(P1), g.size(Loc::Hand(P1)), g.actions()), (1, 0, 2, 2));
}

#[test]
fn litter_by_a_way_takes_no_debt() {
    let mut g = ready(&["Litter"], &["Way of the Ox"], &[id::LITTER], &COPPERS);
    g.play(id::LITTER);
    g.step(card(id::WAY_OF_THE_OX));
    assert_eq!((g.debt(P0), g.size(Loc::Hand(P0)), g.actions()), (0, 0, 2));
}

#[test]
fn litter_s_draw_is_its_owner_s() {
    unseen(P1, holding(&["Litter"], id::LITTER, 2), &[card(id::LITTER)]);
}

/// In Debt nothing is bought, no card and no Event; one coin pays one, and the Buy stays.
#[test]
fn litter_s_debt_stops_every_purchase_until_it_is_paid_in_the_buy_phase() {
    let mut g = ready(&["Litter", "Village"], &["Practice", "Credit"], &[id::LITTER], &COPPERS);
    g.play(id::LITTER);
    g.until(P0, Phase::Buy);
    g.add_coins(5);
    assert_eq!(g.legal(), [Choice::Stop, Choice::PAY_DEBT]);
    g.step(Choice::PAY_DEBT);
    assert_eq!((g.coins(), g.buys(), g.debt(P0)), (4, 1, 0));
    assert!(["Practice", "Credit", "Village"].iter().all(|n| names(&g).contains(n)));
}

// Change

#[test]
fn change_in_debt_gives_three_coins_alone() {
    let mut g = ready(&["Change"], &[], &[id::CHANGE, id::COPPER], &COPPERS);
    g.set_debt(P0, 1);
    let trash = g.size(Loc::Trash);
    g.play(id::CHANGE);
    assert!(!asked_by(&g, id::CHANGE));
    assert_eq!((g.coins(), g.debt(P0), g.size(Loc::Hand(P0)), g.size(Loc::Trash)), (3, 1, 1, trash));
}

/// Card trashed, card gained, Debt taken: the coins alone are compared; no Potion or Debt counts.
#[test]
fn change_gains_a_dearer_card_for_the_difference_in_debt() {
    let piles = ["Change", "Familiar", "Smithy", "Village", "Overlord", "City Quarter", "Festival"];
    for (t, gain, debt) in [
        (id::COPPER, id::PROVINCE, 8),
        (id::COPPER, id::FAMILIAR, 3),
        (id::CURSE, id::ESTATE, 2),
        (id::ESTATE, id::GOLD, 4),
        (id::FAMILIAR, id::SMITHY, 1),
        (id::OVERLORD, id::SILVER, 3),
        (id::GOLD, id::PROVINCE, 2),
    ] {
        let mut g = ready(&piles, &[], &[id::CHANGE, t], &COPPERS);
        g.play(id::CHANGE);
        assert_eq!(g.legal(), [card(t)], "required");
        g.step(card(t));
        let list = names(&g);
        assert!(!g.legal().contains(&Choice::Stop), "required");
        for c in [id::OVERLORD, id::CITY_QUARTER, id::COPPER, id::CURSE, t] {
            assert!(!list.contains(&c.name()), "{} for {}", c.name(), t.name());
        }
        g.step(card(gain));
        assert_eq!((g.debt(P0), got(&g, P0, gain), g.coins()), (debt, 1, 0), "{} to {}", t.name(), gain.name());
    }
}

#[test]
fn change_with_no_dearer_card_or_no_hand_takes_no_debt() {
    let mut g = ready(&["Change"], &[], &[id::CHANGE, id::PROVINCE], &COPPERS);
    g.play(id::CHANGE);
    g.step(card(id::PROVINCE));
    assert_eq!((g.debt(P0), g.size(Loc::Discard(P0)), g.count(Loc::Trash, id::PROVINCE) > 0), (0, 0, true));
    assert!(!asked_by(&g, id::CHANGE));
    let mut g = ready(&["Change"], &[], &[id::CHANGE], &COPPERS);
    g.play(id::CHANGE);
    assert_eq!((g.debt(P0), g.coins(), g.size(Loc::Discard(P0))), (0, 0, 0));
    assert!(!asked_by(&g, id::CHANGE));
}

/// Two Highways: Estate and Copper both cost 0, Silver 1, Gold 4.
#[test]
fn change_reads_the_costs_as_they_are_now() {
    let mut g = ready(&["Change", "Highway"], &[], &[id::HIGHWAY, id::HIGHWAY, id::CHANGE, id::ESTATE], &[]);
    g.play(id::HIGHWAY);
    g.play(id::HIGHWAY);
    g.play(id::CHANGE);
    g.step(card(id::ESTATE));
    let list = names(&g);
    assert!(list.contains(&"Silver") && !list.contains(&"Copper") && !list.contains(&"Curse"), "{list:?}");
    g.step(card(id::GOLD));
    assert_eq!(g.debt(P0), 4);
}

/// Cheap on Village: 2, so an Estate gains no Village and a Copper takes 2 Debt for it.
#[test]
fn change_reads_cheap() {
    for (t, debt) in [(id::ESTATE, None), (id::COPPER, Some(2))] {
        let mut g = Game::traits(&["Change", "Village"], &["Cheap"], &[("Cheap", "Village")]);
        g.ask_everything();
        g.arrange(P0, &[id::CHANGE, t], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::CHANGE);
        g.step(card(t));
        assert_eq!(names(&g).contains(&"Village"), debt.is_some());
        if let Some(n) = debt {
            g.step(card(id::VILLAGE));
            assert_eq!(g.debt(P0), n);
        }
    }
}

/// The first play takes a Debt of 1; with the 3 coins held it may be paid at any time in the turn,
/// also before the second play reads it, which then trashes again.
#[test]
fn change_under_throne_room_lets_its_player_pay_between_the_plays() {
    let mut g = ready(&["Change", "Throne Room"], &[], &[id::THRONE_ROOM, id::CHANGE, id::ESTATE, id::CURSE], &[]);
    g.add_coins(3);
    g.play(id::THRONE_ROOM);
    g.step(card(id::CHANGE));
    g.step(card(id::ESTATE));
    g.step(card(id::SILVER));
    assert_eq!(g.debt(P0), 1);
    let mut kept = g;
    if kept.legal().contains(&Choice::PAY_DEBT) && !kept.past_actions() {
        kept.step(Choice::Stop);
    }
    assert_eq!((kept.debt(P0), kept.coins()), (1, 6));
    assert!(!g.past_actions() && g.legal().contains(&Choice::PAY_DEBT), "no chance to pay: {:?}", g.asks());
    g.step(Choice::PAY_DEBT);
    if g.legal().contains(&Choice::Stop) {
        g.step(Choice::Stop);
    }
    assert!(asked_by(&g, id::CHANGE), "{:?}", g.asks());
    g.step(card(id::CURSE));
    g.step(card(id::ESTATE));
    assert_eq!((g.debt(P0), g.coins()), (2, 2));
}

#[test]
fn change_paid_off_before_the_play_trashes() {
    let mut g = ready(&["Change"], &[], &[id::CHANGE, id::ESTATE], &[]);
    g.set_debt(P0, 2);
    g.add_coins(2);
    g.step(Choice::PAY_DEBT);
    g.step(Choice::PAY_DEBT);
    g.play(id::CHANGE);
    assert_eq!(g.legal(), [card(id::ESTATE)]);
}

#[test]
fn change_from_the_supply_and_twice_by_carriage() {
    for (by, mut g) in commanded(id::CHANGE, &[id::ESTATE], &COPPERS) {
        if asked_by(&g, id::CHANGE) && g.legal().contains(&card(id::ESTATE)) {
            g.step(card(id::ESTATE));
        }
        g.step(card(id::SILVER));
        assert_eq!((g.debt(P0), got(&g, P0, id::SILVER)), (1, 1), "{}", by.name());
    }
    let mut g = Game::with_carriage("Change", &[id::CHANGE, id::ESTATE], &COPPERS);
    g.play(id::CHANGE);
    g.step(card(id::SILVER));
    g.call_carriage();
    assert_eq!((g.coins(), g.debt(P0)), (3, 1), "the second play finds the Debt");
}

/// The possessed player's Debt is read; the possessor gains the card and the Debt.
#[test]
fn change_in_a_possessed_turn() {
    let mut g = possessed(&["Change"], &[id::CHANGE, id::ESTATE, id::COPPER], &COPPERS);
    g.set_debt(P0, 5);
    g.play(id::CHANGE);
    g.step(card(id::ESTATE));
    g.step(card(id::SILVER));
    assert_eq!((g.debt(P0), g.debt(P1), got(&g, P0, id::SILVER)), (6, 0, 1));
    assert_eq!(g.count(Loc::PossessedTrash(P1), id::ESTATE), 1);
    let mut g = possessed(&["Change"], &[id::CHANGE, id::ESTATE], &COPPERS);
    g.set_debt(P1, 5);
    g.play(id::CHANGE);
    assert_eq!((g.coins(), g.debt(P1), g.debt(P0)), (3, 5, 0));
}

/// Rats trashed draws a card before the gain; Market Square asks at the trash; a Watchtower
/// trashes the gained card, and the Debt is taken all the same.
#[test]
fn change_with_windows_at_the_trash_and_at_the_gain() {
    let piles = ["Change", "Rats", "Market Square", "Watchtower", "Smithy"];
    let mut g = ready(&piles, &[], &[id::CHANGE, id::RATS, id::MARKET_SQUARE], &[id::GOLD]);
    g.play(id::CHANGE);
    g.step(card(id::RATS));
    for _ in 0..4 {
        if asked_by(&g, id::CHANGE) {
            break;
        }
        g.step(own(&g)[0]);
    }
    assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1, "Rats drew");
    assert_eq!(got(&g, P0, id::GOLD), 1, "Market Square");
    g.step(card(id::PROVINCE));
    assert_eq!((g.debt(P0), got(&g, P0, id::PROVINCE)), (4, 1));

    let mut g = ready(&piles, &[], &[id::CHANGE, id::COPPER, id::WATCHTOWER], &[]);
    let trash = g.count(Loc::Trash, id::SMITHY);
    g.play(id::CHANGE);
    g.step(card(id::COPPER));
    g.step(card(id::SMITHY));
    g.step(card(id::WATCHTOWER));
    g.step(Choice::Mode(0));
    if asked_by(&g, id::WATCHTOWER) || g.asks().is_some_and(|a| a.2 == 1) {
        g.step(Choice::Stop);
    }
    assert_eq!((g.debt(P0), g.count(Loc::Trash, id::SMITHY)), (4, trash + 1));
}

/// Nomads gives 2 coins as it is gained, and the Debt follows.
#[test]
fn change_s_debt_comes_after_a_gain_that_gives_coins() {
    let mut g = ready(&["Change", "Nomads"], &[], &[id::CHANGE, id::COPPER], &[]);
    g.play(id::CHANGE);
    g.step(card(id::COPPER));
    take(&mut g, id::NOMADS);
    assert_eq!((g.debt(P0), g.coins()), (4, 2));
}

// Snake Witch

const WITCH: CardId = id::SNAKE_WITCH;
const NEST: [&str; 5] = ["Snake Witch", "Moat", "Throne Room", "King's Court", "Royal Carriage"];

fn curses(g: &Game, p: Player) -> u8 {
    got(g, p, id::CURSE)
}

#[test]
fn snake_witch_with_no_name_twice_may_go_back_for_a_curse() {
    let g = {
        let mut g = ready(&NEST, &[], &[WITCH, id::COPPER, id::ESTATE], &[id::SILVER]);
        g.play(WITCH);
        g
    };
    assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 1));
    assert!(asked_by(&g, WITCH));
    assert_eq!(g.known(P1, Loc::Hand(P0)), 0, "nothing shown yet");
    let before = pile(&g, WITCH);
    let (mut no, mut back) = (g, g);
    no.step(Choice::Stop);
    assert_eq!((curses(&no, P1), pile(&no, WITCH), no.known(P1, Loc::Hand(P0))), (0, before, 0));
    yes(&mut back);
    assert_eq!((curses(&back, P1), pile(&back, WITCH), back.known(P1, Loc::Hand(P0))), (1, before + 1, 3));
    assert_eq!((back.count(Loc::InPlay(P0), WITCH), curses(&back, P0)), (0, 0));
}

/// The hand after the draw is what counts, both ways; an empty one has no name twice.
#[test]
fn snake_witch_looks_at_the_hand_after_the_draw() {
    for (hand, top, asks) in [
        (&[id::COPPER][..], &[id::COPPER][..], false),
        (&[id::ESTATE, id::ESTATE], &[id::SILVER], false),
        (&[id::COPPER, id::SILVER], &[], true),
        (&[], &[id::COPPER], true),
        (&[], &[], true),
        (&[WITCH], &[WITCH], false),
        (&[WITCH], &[id::COPPER], true),
    ] {
        let mut g = ready(&NEST, &[], &[&[WITCH], hand].concat(), top);
        g.play(WITCH);
        assert_eq!(asked_by(&g, WITCH), asks, "{hand:?} {top:?}");
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
        if asks {
            yes(&mut g);
            assert_eq!(curses(&g, P1), 1);
        }
    }
}

#[test]
fn snake_witch_with_an_empty_curse_pile_or_an_empty_pile_of_its_own() {
    let mut g = ready(&NEST, &[], &[WITCH, id::COPPER], &[]);
    let (n, own) = (pile(&g, id::CURSE), pile(&g, WITCH));
    g.drain(id::CURSE, n);
    g.drain(WITCH, own);
    let empty = g.s.empty_supply_piles();
    g.play(WITCH);
    yes(&mut g);
    assert_eq!((pile(&g, WITCH), curses(&g, P1), g.s.empty_supply_piles()), (1, 0, empty - 1));
}

/// Kept on the first play it may go back on a later one; once back, nothing more.
#[test]
fn snake_witch_played_again_goes_back_once() {
    let deck = [id::SILVER, id::ESTATE, id::GOLD];
    for first in [false, true] {
        let mut g = ready(&NEST, &[], &[id::KINGS_COURT, WITCH, id::COPPER], &deck);
        let before = pile(&g, WITCH);
        g.play(id::KINGS_COURT);
        g.step(card(WITCH));
        if !first {
            g.step(Choice::Stop);
            assert!(asked_by(&g, WITCH));
        }
        yes(&mut g);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Action)), "no more questions");
        assert_eq!((curses(&g, P1), pile(&g, WITCH)), (1, before + 1));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (4, 3), "each play draws and gives its Action");
    }
}

/// Another Snake Witch in play is not this one.
#[test]
fn snake_witch_already_back_does_not_take_another_copy_from_play() {
    let mut g = ready(&NEST, &[], &[WITCH, id::THRONE_ROOM, WITCH], &[id::SILVER, id::ESTATE, id::GOLD]);
    g.play(WITCH);
    if asked_by(&g, WITCH) {
        g.step(Choice::Stop);
    }
    let before = pile(&g, WITCH);
    g.play(id::THRONE_ROOM);
    g.step(card(WITCH));
    yes(&mut g);
    assert_eq!((pile(&g, WITCH), g.count(Loc::InPlay(P0), WITCH), curses(&g, P1)), (before + 1, 1, 1));
    assert!(!asked_by(&g, WITCH));
}

/// Played where it is not in play it cannot go back, and gives no Curse.
#[test]
fn snake_witch_played_in_place_gives_no_curse() {
    let plays = commanded(WITCH, &[id::SILVER], &COPPERS);
    assert_eq!(plays.len(), 4);
    for (by, mut g) in plays {
        let before = pile(&g, WITCH);
        if asked_by(&g, WITCH) {
            yes(&mut g);
        }
        assert_eq!((curses(&g, P1), pile(&g, WITCH), g.size(Loc::Hand(P0))), (0, before, 2), "{}", by.name());
    }
}

#[test]
fn snake_witch_and_royal_carriage() {
    let hand = [WITCH, id::GOLD];
    let mut g = Game::with_carriage("Snake Witch", &hand, &[id::SILVER, id::ESTATE]);
    g.play(WITCH);
    let mut back = g;
    yes(&mut back);
    assert!(!back.legal().contains(&card(id::ROYAL_CARRIAGE)), "it left play");
    g.step(Choice::Stop);
    g.call_carriage();
    yes(&mut g);
    assert_eq!(curses(&g, P1), 1);
}

/// Moat answers the play, also one that gives no Curse; shown, no Curse comes and the card goes
/// back all the same.
#[test]
fn snake_witch_and_moat() {
    for shown in [false, true] {
        let mut g = ready(&NEST, &[], &[WITCH, id::GOLD], &[id::SILVER]);
        g.arrange(P1, &[id::MOAT, id::COPPER], &COPPERS, &[], &[]);
        let before = pile(&g, WITCH);
        g.play(WITCH);
        assert_eq!(g.asks().map(|a| a.0), Some(P1));
        g.step(if shown { card(id::MOAT) } else { Choice::Stop });
        while g.asks().is_some_and(|a| a.0 == P1) {
            g.step(Choice::Stop);
        }
        yes(&mut g);
        assert_eq!((curses(&g, P1), pile(&g, WITCH)), (u8::from(!shown), before + 1));
    }
}

/// Possessed, the player's opponent is the possessor, who gains the Curse; the hand was the
/// possessor's to see already.
#[test]
fn snake_witch_in_a_possessed_turn() {
    let mut g = possessed(&["Snake Witch"], &[WITCH, id::GOLD], &[id::SILVER, id::COPPER]);
    let before = pile(&g, WITCH);
    g.play(WITCH);
    yes(&mut g);
    assert_eq!((curses(&g, P0), curses(&g, P1), pile(&g, WITCH)), (1, 0, before + 1));
}

#[test]
fn snake_witch_by_a_way_gives_no_curse() {
    let mut g = ready(&NEST, &["Way of the Horse"], &[WITCH, id::GOLD], &[id::SILVER, id::COPPER]);
    g.play(WITCH);
    g.step(card(id::WAY_OF_THE_HORSE));
    assert_eq!((curses(&g, P1), g.size(Loc::Hand(P0))), (0, 3));
}

/// What it drew and what its owner holds stay hidden when nothing is shown.
#[test]
fn snake_witch_not_shown_shows_nothing() {
    let w = worlds(&NEST, id::GOLD, id::SILVER, |g, x, y| {
        g.arrange(P0, &[WITCH, id::COPPER, x], &[id::ESTATE, y], &[], &[]);
        g.action_phase();
    });
    unseen(P1, w, &[card(WITCH), Choice::Stop]);
    unseen(P1, holding(&["Snake Witch"], WITCH, 1), &[card(WITCH)]);
}

/// Shown, the whole hand is known, and no card of the deck.
#[test]
fn snake_witch_shown_shows_the_hand_alone() {
    let w = worlds(&NEST, id::GOLD, id::DUCHY, |g, x, y| {
        g.arrange(P0, &[WITCH, id::COPPER], &[id::ESTATE, x, y], &[], &[]);
        g.action_phase();
    });
    let [mut a, mut b] = w;
    for g in [&mut a, &mut b] {
        g.play(WITCH);
        yes(g);
        assert_eq!((g.known(P1, Loc::Hand(P0)), g.known(P1, Loc::Deck(P0))), (2, 0));
    }
    assert!(a.s.observe(P1) == b.s.observe(P1));
}

// Capital City

const CAPITAL: CardId = id::CAPITAL_CITY;

/// (coins, hand, discard pile) at each end of the play.
fn ends(g: &Game, by: CardId) -> BTreeSet<(u16, u16, u16)> {
    g.every_end(Asker::Card(by)).iter().map(|g| (g.coins(), g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)))).collect()
}

fn set(all: &[(u16, u16, u16)]) -> BTreeSet<(u16, u16, u16)> {
    all.iter().copied().collect()
}

#[test]
fn capital_city_offers_the_discard_and_then_the_payment() {
    let play = |hand: &[CardId], top: &[CardId], coins: u16| {
        let mut g = ready(&["Capital City"], &[], &[&[CAPITAL], hand].concat(), top);
        g.add_coins(coins);
        g.play(CAPITAL);
        g
    };
    let g = play(&[id::ESTATE, id::SILVER], &COPPERS, 0);
    assert_eq!(g.actions(), 2);
    assert_eq!(ends(&g, CAPITAL), set(&[(0, 3, 0), (2, 1, 2), (0, 3, 2)]));
    let g = play(&[id::ESTATE, id::SILVER], &COPPERS, 1);
    assert_eq!(ends(&g, CAPITAL), set(&[(1, 3, 0), (3, 1, 2), (1, 3, 2)]));
    let g = play(&[id::ESTATE, id::SILVER], &COPPERS, 2);
    assert_eq!(ends(&g, CAPITAL), set(&[(2, 3, 0), (0, 5, 0), (4, 1, 2), (2, 3, 2)]));
    let g = play(&[], &COPPERS, 0);
    assert_eq!(ends(&g, CAPITAL), set(&[(0, 1, 0), (0, 0, 1)]), "one card may be discarded for nothing");
    let g = play(&[], &[], 0);
    assert_eq!(ends(&g, CAPITAL), set(&[(0, 0, 0)]));
    let g = play(&[], &[], 2);
    assert_eq!(ends(&g, CAPITAL), set(&[(2, 0, 0), (0, 0, 0)]), "2 may be paid with no card to draw");
    let g = play(&[id::GOLD, id::SILVER], &[], 0);
    assert_eq!(ends(&g, CAPITAL), set(&[(0, 2, 0), (2, 0, 2), (0, 2, 0)]), "the discarded cards are drawn again");
}

#[test]
fn capital_city_and_the_tokens_that_take_one() {
    use crate::state::Tokens;
    let piles = ["Capital City", "Relic"];
    let mut g = ready(&piles, &[], &[CAPITAL, id::ESTATE, id::GOLD, id::SILVER], &COPPERS);
    g.set_tokens(P0, 0, 0, Tokens::MINUS_CARD);
    g.play(CAPITAL);
    assert_eq!(ends(&g, CAPITAL), set(&[(0, 3, 0), (2, 1, 2), (0, 3, 2)]));
    let mut g = ready(&piles, &[], &[CAPITAL, id::ESTATE], &COPPERS);
    g.set_tokens(P0, 0, 0, Tokens::MINUS_COIN);
    g.play(CAPITAL);
    assert_eq!(ends(&g, CAPITAL), set(&[(0, 2, 0), (1, 0, 2)]), "one coin does not pay");
}

/// Debt is paid at each of its decisions: with 2 coins and a Debt of 1 the payment is gone.
#[test]
fn capital_city_and_debt() {
    let mut g = ready(&["Capital City"], &[], &[CAPITAL, id::ESTATE, id::SILVER], &COPPERS);
    g.set_debt(P0, 1);
    g.add_coins(2);
    g.play(CAPITAL);
    assert_eq!(ends(&g, CAPITAL), set(&[(2, 3, 0), (0, 5, 0), (4, 1, 2), (2, 3, 2), (1, 3, 0), (3, 1, 2), (1, 3, 2),]));
}

#[test]
fn capital_city_through_every_host() {
    for &host in Host::of(CAPITAL) {
        let mut g = hosted(host, CAPITAL, &[id::ESTATE, id::ESTATE], &[]);
        let mut n = 0;
        while !g.past_actions() && n < 20 && g.asks().map(|a| a.1) != Some(Asker::Turn(Phase::Action)) {
            g.step(own(&g)[0]);
            n += 1;
        }
        host.again(&mut g);
        assert_eq!(u16::from(g.actions()), 2 * host.plays(), "{host:?}");
    }
}

/// A Tunnel discarded asks before the payment is offered.
#[test]
fn capital_city_discarding_a_tunnel() {
    let mut g = ready(&["Capital City", "Tunnel"], &[], &[CAPITAL, id::TUNNEL], &COPPERS);
    g.play(CAPITAL);
    let mut golds = BTreeSet::new();
    let mut open = vec![g];
    while let Some(g) = open.pop() {
        if g.asks().map(|a| a.1) == Some(Asker::Turn(Phase::Action)) && g.asks().map(|a| a.2) == Some(0) {
            golds.insert((g.coins(), got(&g, P0, id::GOLD), g.size(Loc::Hand(P0))));
            continue;
        }
        for c in g.legal() {
            let mut n = g;
            n.step(c);
            open.push(n);
        }
    }
    let want = [(0, 0, 2), (2, 0, 0), (2, 1, 0), (0, 0, 2), (0, 1, 2)];
    assert_eq!(golds, want.into_iter().collect());
}

/// Two cards discarded at once: the other player sees the number and the top one.
#[test]
fn capital_city_s_discard_shows_its_top_card() {
    let [a, b] = [[id::GOLD, id::SILVER], [id::SILVER, id::GOLD]].map(|[x, y]| {
        let top = [id::COPPER, id::COPPER, id::COPPER, y];
        let mut g = ready(&["Capital City"], &[], &[CAPITAL, id::ESTATE, x], &top);
        g.play(CAPITAL);
        let ends = g.every_end(Asker::Card(CAPITAL)).into_iter();
        let end = ends
            .filter(|g| g.coins() == 2)
            .find(|g| g.count(Loc::Hand(P0), id::ESTATE) == 1 && g.top_of_discard(P0) == Some(id::COPPER));
        end.expect("the Copper over the other card")
    });
    assert_eq!(a.known(P1, Loc::Discard(P0)), 1);
    assert!(a.s.observe(P1) == b.s.observe(P1), "the card under the top one shows");
}

#[test]
fn capital_city_in_a_possessed_turn() {
    let mut g = possessed(&["Capital City"], &[CAPITAL, id::GOLD, id::SILVER], &COPPERS);
    g.play(CAPITAL);
    let all: BTreeSet<_> = g
        .every_end(Asker::Card(CAPITAL))
        .iter()
        .map(|g| (g.coins(), g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1))))
        .collect();
    assert_eq!(all, set(&[(0, 3, 0), (2, 1, 2), (0, 3, 2)]));
}

// Galleria

const GALLERIA: CardId = id::GALLERIA;

#[test]
fn galleria_gives_a_buy_for_each_gain_that_costs_three_or_four() {
    let piles = ["Galleria", "Village", "Smithy", "Festival", "Familiar", "City Quarter", "Moat"];
    for (c, n) in [
        (id::SILVER, 1),
        (id::VILLAGE, 1),
        (id::SMITHY, 1),
        (id::ESTATE, 0),
        (id::FESTIVAL, 0),
        (id::MOAT, 0),
        (id::COPPER, 0),
        (id::GOLD, 0),
    ] {
        let mut g = ready(&piles, &[], &[GALLERIA], &[]);
        g.play(GALLERIA);
        assert_eq!(g.coins(), 3);
        g.until(P0, Phase::Buy);
        g.add_coins(5);
        take(&mut g, c);
        assert_eq!(g.buys(), n, "{}", c.name());
    }
    // 3 and a Potion is not 3, nor is a Debt a coin.
    let mut g = ready(&piles, &[], &[GALLERIA, id::POTION], &[]);
    g.play(GALLERIA);
    g.until(P0, Phase::Treasure);
    g.play(id::POTION);
    g.until(P0, Phase::Buy);
    g.set_buys(2);
    let mut other = g;
    take(&mut g, id::FAMILIAR);
    assert_eq!(g.buys(), 1);
    take(&mut other, id::CITY_QUARTER);
    assert_eq!(other.buys(), 1);
}

#[test]
fn galleria_buys_on_and_on_with_the_buys_it_gives() {
    let mut g = ready(&["Galleria"], &[], &[GALLERIA], &[]);
    g.play(GALLERIA);
    g.until(P0, Phase::Buy);
    g.add_coins(6);
    for _ in 0..3 {
        take(&mut g, id::SILVER);
    }
    assert_eq!((g.buys(), g.coins(), got(&g, P0, id::SILVER)), (1, 0, 3));
}

/// Costs as they are at the gain: with a Highway Silver is 2 and a Duchy 4.
#[test]
fn galleria_reads_the_cost_at_the_gain() {
    for (c, n) in [(id::SILVER, 0), (id::DUCHY, 1), (id::GOLD, 0)] {
        let mut g = ready(&["Galleria", "Highway"], &[], &[id::HIGHWAY, GALLERIA], &[]);
        g.play(id::HIGHWAY);
        g.play(GALLERIA);
        g.until(P0, Phase::Buy);
        g.add_coins(5);
        take(&mut g, c);
        assert_eq!(g.buys(), n, "{}", c.name());
    }
}

#[test]
fn galleria_twice_and_from_the_supply_and_its_order_with_the_gain() {
    for &host in Host::of(GALLERIA) {
        let mut g = hosted(host, GALLERIA, &[], &[]);
        host.again(&mut g);
        g.until(P0, Phase::Buy);
        let n = host.plays();
        assert_eq!(g.coins(), 3 * n);
        take(&mut g, id::SILVER);
        assert_eq!(u16::from(g.buys()), n, "{host:?}");
    }
    let piles = ["Galleria", "Workshop", "Festival"];
    for (order, n) in [([id::WORKSHOP, GALLERIA], 2), ([GALLERIA, id::WORKSHOP], 3)] {
        let mut g = ready(&piles, &[], &[id::FESTIVAL, order[0], order[1]], &[]);
        g.play(id::FESTIVAL);
        for c in order {
            g.play(c);
            if c == id::WORKSHOP {
                take(&mut g, id::SILVER);
            }
        }
        assert_eq!(g.buys(), n, "{order:?}");
    }
}

/// Another player's gain, a possessed player's (the possessor gains), and a later turn give none.
#[test]
fn galleria_listens_to_its_player_in_its_turn() {
    let mut g = ready(&["Galleria", "Swindler", "Village"], &[], &[id::VILLAGE, GALLERIA, id::SWINDLER], &[]);
    g.arrange(P1, &[], &[id::SILVER], &[], &[]);
    g.play(id::VILLAGE);
    g.play(GALLERIA);
    g.play(id::SWINDLER);
    if asked_by(&g, id::SWINDLER) {
        take(&mut g, id::SILVER);
    }
    assert_eq!((g.buys(), got(&g, P1, id::SILVER)), (1, 1));

    let mut g = possessed(&["Galleria"], &[GALLERIA], &COPPERS);
    g.play(GALLERIA);
    g.until(P1, Phase::Buy);
    g.set_buys(2);
    take(&mut g, id::SILVER);
    assert_eq!((g.buys(), got(&g, P0, id::SILVER)), (1, 1));

    let mut g = ready(&["Galleria"], &[], &[GALLERIA], &COPPERS);
    g.play(GALLERIA);
    g.next_turn();
    g.next_turn();
    assert_eq!(g.turn().0, P0);
    g.until(P0, Phase::Buy);
    g.set_buys(2);
    g.add_coins(3);
    take(&mut g, id::SILVER);
    assert_eq!(g.buys(), 1);
}

/// A gained card a Watchtower trashes, and a Horse from outside the Supply, count too.
#[test]
fn galleria_counts_a_gain_that_is_moved_and_a_horse() {
    let mut g = ready(&["Galleria", "Watchtower"], &[], &[GALLERIA, id::WATCHTOWER], &[]);
    g.play(GALLERIA);
    g.until(P0, Phase::Buy);
    take(&mut g, id::SILVER);
    for _ in 0..3 {
        if g.asks().map(|a| a.1) == Some(Asker::Turn(Phase::Buy)) && g.asks().map(|a| a.2) == Some(0) {
            break;
        }
        let c = [card(id::WATCHTOWER), Choice::Mode(0), card(GALLERIA)].into_iter().find(|c| g.legal().contains(c));
        g.step(c.unwrap_or(Choice::Stop));
    }
    assert_eq!((g.buys(), got(&g, P0, id::SILVER)), (1, 0));

    let mut g = ready(&["Galleria", "Village"], &["Demand"], &[GALLERIA], &COPPERS);
    g.play(GALLERIA);
    g.until(P0, Phase::Buy);
    g.add_coins(2);
    take(&mut g, id::DEMAND);
    take(&mut g, id::VILLAGE);
    assert_eq!(g.buys(), 2, "a Horse and a Village");
}

// Groundskeeper

const KEEPER: CardId = id::GROUNDSKEEPER;

#[test]
fn groundskeeper_gives_a_token_for_each_victory_card() {
    let piles = ["Groundskeeper", "Mill", "Harem", "Village"];
    for (c, n) in [
        (id::ESTATE, 1),
        (id::DUCHY, 1),
        (id::PROVINCE, 1),
        (id::MILL, 1),
        (id::HAREM, 1),
        (id::SILVER, 0),
        (id::CURSE, 0),
        (id::VILLAGE, 0),
    ] {
        let mut g = ready(&piles, &[], &[KEEPER], &COPPERS);
        g.play(KEEPER);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1));
        g.until(P0, Phase::Buy);
        g.add_coins(8);
        take(&mut g, c);
        assert_eq!(g.vp_tokens(), [n, 0], "{}", c.name());
    }
}

#[test]
fn groundskeeper_each_play_counts_and_the_card_need_not_stay() {
    for &host in Host::of(KEEPER) {
        let mut g = hosted(host, KEEPER, &[], &[]);
        host.again(&mut g);
        g.until(P0, Phase::Buy);
        g.add_coins(5);
        take(&mut g, id::DUCHY);
        assert_eq!(g.vp_tokens(), [host.plays() as i16, 0], "{host:?}");
    }
    // The first play registers it, the second returns it to its pile by the Way.
    let mut g = ready(&["Groundskeeper", "Throne Room"], &["Way of the Horse"], &[id::THRONE_ROOM, KEEPER], &COPPERS);
    g.play(id::THRONE_ROOM);
    g.step(Choice::Stop);
    g.step(card(KEEPER));
    g.step(Choice::Stop);
    g.step(card(id::WAY_OF_THE_HORSE));
    assert_eq!(g.count(Loc::InPlay(P0), KEEPER), 0);
    g.until(P0, Phase::Buy);
    g.add_coins(5);
    take(&mut g, id::DUCHY);
    assert_eq!(g.vp_tokens(), [1, 0]);
}

/// Not the other player's gain, not in a possessed turn, not in a later turn.
#[test]
fn groundskeeper_listens_to_its_player_in_its_turn() {
    let mut g = ready(&["Groundskeeper", "Swindler"], &[], &[KEEPER, id::SWINDLER], &COPPERS);
    g.arrange(P1, &[], &[id::DUCHY], &[], &[]);
    g.play(KEEPER);
    g.play(id::SWINDLER);
    if asked_by(&g, id::SWINDLER) {
        take(&mut g, id::DUCHY);
    }
    assert_eq!((g.vp_tokens(), got(&g, P1, id::DUCHY)), ([0, 0], 1));

    let mut g = possessed(&["Groundskeeper"], &[KEEPER], &COPPERS);
    g.play(KEEPER);
    g.until(P1, Phase::Buy);
    g.add_coins(5);
    take(&mut g, id::DUCHY);
    assert_eq!(g.vp_tokens(), [0, 0]);

    let mut g = ready(&["Groundskeeper"], &[], &[KEEPER], &COPPERS);
    g.play(KEEPER);
    g.next_turn();
    g.next_turn();
    g.until(P0, Phase::Buy);
    g.add_coins(5);
    take(&mut g, id::DUCHY);
    assert_eq!(g.vp_tokens(), [0, 0]);
}

// Credit

const EVENTS: [&str; 3] = ["Practice", "Credit", "Asceticism"];

#[test]
fn credit_gains_an_action_or_treasure_and_takes_its_cost_in_debt() {
    let piles = ["Village", "Familiar", "Overlord", "Harem", "Mill", "King's Court", "Fairgrounds"];
    let g = {
        let mut g = buying(&piles, &EVENTS, &[], &COPPERS, 2, 1);
        g.step(card(id::CREDIT));
        g
    };
    assert_eq!((g.coins(), g.debt(P0)), (0, 0));
    let list = names(&g);
    for (c, ok) in [
        (id::COPPER, true),
        (id::SILVER, true),
        (id::GOLD, true),
        (id::VILLAGE, true),
        (id::HAREM, true),
        (id::MILL, true),
        (id::KINGS_COURT, true),
        (id::ESTATE, false),
        (id::DUCHY, false),
        (id::PROVINCE, false),
        (id::CURSE, false),
        (id::FAIRGROUNDS, false),
        (id::FAMILIAR, false),
        (id::OVERLORD, false),
        (id::POTION, true),
    ] {
        assert_eq!(list.contains(&c.name()), ok, "{}", c.name());
    }
    assert!(!g.legal().contains(&Choice::Stop), "required");
    for (c, debt) in [(id::COPPER, 0), (id::VILLAGE, 3), (id::KINGS_COURT, 7), (id::GOLD, 6), (id::HAREM, 6)] {
        let mut g = g;
        g.step(card(c));
        assert_eq!((g.debt(P0), got(&g, P0, c)), (debt, 1), "{}", c.name());
    }
}

/// With Debt taken the next purchase waits until it is paid, with a Buy left.
#[test]
fn credit_then_nothing_is_bought_until_the_debt_is_paid() {
    let mut g = buying(&["Village"], &EVENTS, &[], &COPPERS, 9, 2);
    g.step(card(id::CREDIT));
    g.step(card(id::VILLAGE));
    assert_eq!((g.coins(), g.buys(), g.debt(P0)), (7, 1, 3));
    assert_eq!(g.legal(), [Choice::Stop, Choice::PAY_DEBT]);
    for _ in 0..3 {
        g.step(Choice::PAY_DEBT);
    }
    assert!(g.legal().contains(&card(id::CREDIT)) && g.legal().contains(&card(id::SILVER)));
}

/// The cost as it is now, and the price of the Event as it is printed.
#[test]
fn credit_under_highway_and_cheap() {
    let mut g = ready(&["Highway", "Village"], &EVENTS, &[id::HIGHWAY], &COPPERS);
    g.play(id::HIGHWAY);
    g.until(P0, Phase::Buy);
    g.add_coins(1);
    assert!(!g.legal().contains(&card(id::CREDIT)), "an Event is no cheaper");
    g.add_coins(1);
    g.step(card(id::CREDIT));
    g.step(card(id::GOLD));
    assert_eq!(g.debt(P0), 5);
    let mut g = Game::traits(&["Village"], &["Credit", "Cheap"], &[("Cheap", "Village")]);
    g.ask_everything();
    g.arrange(P0, &[], &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Buy);
    g.add_coins(2);
    g.step(card(id::CREDIT));
    g.step(card(id::VILLAGE));
    assert_eq!(g.debt(P0), 2);
}

/// The possessor gains the card and the Debt; the possessed player, with none, buys on.
#[test]
fn credit_in_a_possessed_turn() {
    let k = crate::setup::Kingdom::from_names(&["Village", "Possession"], &["Credit"]).expect("a kingdom");
    let mut g = Game::of(k, Rules::default(), 17);
    g.arrange(P0, &[id::POSSESSION], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::POSSESSION);
    g.next_turn();
    g.until(P1, Phase::Buy);
    g.add_coins(9);
    g.set_buys(2);
    g.step(card(id::CREDIT));
    g.step(card(id::VILLAGE));
    assert_eq!((g.debt(P0), g.debt(P1), got(&g, P0, id::VILLAGE)), (3, 0, 1));
    assert!(g.legal().contains(&card(id::SILVER)) && !g.legal().contains(&Choice::PAY_DEBT));
}

#[test]
fn credit_with_a_watchtower_and_nomads() {
    let mut g = buying(&["Nomads", "Watchtower"], &EVENTS, &[id::WATCHTOWER], &COPPERS, 2, 1);
    g.step(card(id::CREDIT));
    g.step(card(id::NOMADS));
    for _ in 0..4 {
        if g.asks().map(|a| (a.1, a.2)) == Some((Asker::Turn(Phase::Buy), 0)) {
            break;
        }
        let c = [card(id::WATCHTOWER), Choice::Mode(0), card(id::NOMADS)].into_iter().find(|c| g.legal().contains(c));
        g.step(c.unwrap_or(Choice::Stop));
    }
    assert_eq!((g.debt(P0), g.coins(), got(&g, P0, id::NOMADS)), (4, 4, 0), "2 at the gain and 2 at the trash");
}

// Asceticism

/// (coins left, cards in hand, cards trashed) at every end of the Event.
fn ascetic(g: &Game) -> BTreeSet<(u16, u16, u16)> {
    let trash = g.size(Loc::Trash);
    let mut bought = *g;
    bought.step(card(id::ASCETICISM));
    let ends = bought.every_end(Asker::Card(id::ASCETICISM));
    ends.iter().map(|g| (g.coins(), g.size(Loc::Hand(P0)), g.size(Loc::Trash) - trash)).collect()
}

#[test]
fn asceticism_trashes_a_card_a_coin_paid() {
    let hand = [id::ESTATE, id::CURSE, id::ESTATE];
    let g = buying(&["Village"], &EVENTS, &hand, &COPPERS, 5, 1);
    assert_eq!(ascetic(&g), set(&[(3, 3, 0), (2, 2, 1), (1, 1, 2), (0, 0, 3)]));
    let g = buying(&["Village"], &EVENTS, &hand, &COPPERS, 3, 1);
    assert_eq!(ascetic(&g), set(&[(1, 3, 0), (0, 2, 1)]));
    let g = buying(&["Village"], &EVENTS, &hand, &COPPERS, 2, 1);
    assert_eq!(ascetic(&g), set(&[(0, 3, 0)]));
    let g = buying(&["Village"], &EVENTS, &[], &COPPERS, 5, 1);
    assert_eq!(ascetic(&g), set(&[(3, 0, 0)]));
}

/// More cards than a decision has modes.
#[test]
fn asceticism_trashes_nine_cards() {
    let g = buying(&["Village"], &EVENTS, &[id::ESTATE; 7], &COPPERS, 12, 1);
    let mut g2 = g;
    for _ in 0..3 {
        g2.to_hand(P0, id::DUCHY);
    }
    let all = ascetic(&g2);
    assert!(all.contains(&(1, 1, 9)) && all.contains(&(0, 0, 10)), "{all:?}");
    assert_eq!(all.len(), 11);
}

#[test]
fn asceticism_twice_and_then_no_treasure() {
    let mut g = buying(&["Village"], &EVENTS, &[id::ESTATE, id::ESTATE, id::SILVER], &COPPERS, 6, 2);
    for left in [2, 1] {
        g.step(card(id::ASCETICISM));
        let next: Vec<Game> = g
            .every_end(Asker::Card(id::ASCETICISM))
            .into_iter()
            .filter(|g| g.count(Loc::Hand(P0), id::ESTATE) == left - 1 && g.count(Loc::Hand(P0), id::SILVER) == 1)
            .collect();
        g = next[0];
    }
    assert_eq!((g.coins(), g.buys(), g.count(Loc::Hand(P0), id::SILVER)), (0, 0, 1));
    assert_ne!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Treasure)));
}

/// The number is fixed before a trashed Rats draws: the drawn Gold cannot be among the cards.
#[test]
fn asceticism_trashes_from_the_hand_it_was_paid_for() {
    let mut g = buying(&["Rats"], &EVENTS, &[id::RATS, id::ESTATE], &[id::GOLD, id::GOLD], 6, 1);
    let trash = g.count(Loc::Trash, id::GOLD);
    g.step(card(id::ASCETICISM));
    let mut open = vec![g];
    let mut ends = BTreeSet::new();
    while let Some(g) = open.pop() {
        if g.asks().map(|a| (a.1, a.2)) == Some((Asker::Turn(Phase::Buy), 0)) || g.turn().0 == P1 {
            ends.insert((g.coins(), g.count(Loc::Trash, id::GOLD) - trash, g.count(Loc::Hand(P0), id::GOLD)));
            continue;
        }
        for c in g.legal() {
            let mut n = g;
            n.step(c);
            open.push(n);
        }
    }
    assert!(ends.iter().all(|e| e.1 == 0), "a card drawn by the trash was trashed: {ends:?}");
}

/// Everyone sees the trashed cards, and nobody the hand that is left.
#[test]
fn asceticism_shows_the_trashed_cards_alone() {
    let [a, b] = [[id::GOLD, id::SILVER], [id::SILVER, id::GOLD]].map(|[kept, under]| {
        let mut g = buying(&["Village"], &EVENTS, &[id::ESTATE, kept], &[under], 3, 2);
        g.step(card(id::ASCETICISM));
        let end =
            g.every_end(Asker::Card(id::ASCETICISM)).into_iter().find(|g| g.count(Loc::Hand(P0), id::ESTATE) == 0);
        end.expect("the Estate trashed")
    });
    assert!(a.s.observe(P1) == b.s.observe(P1));
}

#[test]
fn asceticism_in_a_possessed_turn_sets_the_cards_aside() {
    let k = crate::setup::Kingdom::from_names(&["Village", "Possession"], &["Asceticism"]).expect("a kingdom");
    let mut g = Game::of(k, Rules { auto_single: false }, 17);
    g.arrange(P0, &[id::POSSESSION], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::POSSESSION);
    g.next_turn();
    g.arrange(P1, &[id::ESTATE, id::DUCHY], &COPPERS, &[], &[]);
    g.until(P1, Phase::Buy);
    g.add_coins(4);
    g.step(card(id::ASCETICISM));
    assert_eq!(g.actor(), Some(P0));
    let most =
        g.every_end(Asker::Card(id::ASCETICISM)).into_iter().map(|g| (g.size(Loc::PossessedTrash(P1)), g.coins()));
    assert_eq!(most.collect::<BTreeSet<_>>(), [(0, 2), (1, 1), (2, 0)].into_iter().collect());
}

// Practice

const DRILL: CardId = id::PRACTICE;

/// P0 has bought Practice with `held` in hand, 3 coins and one Buy.
fn drilled(piles: &[&str], sideways: &[&str], held: &[CardId], top: &[CardId]) -> Game {
    let mut g = buying(piles, &[&["Practice"], sideways].concat(), held, top, 3, 1);
    g.step(card(DRILL));
    g
}

#[test]
fn practice_plays_an_action_of_the_hand_twice_or_none() {
    let mut g = drilled(&["Smithy", "Village"], &[], &[id::SMITHY, id::SILVER, id::VILLAGE], &COPPERS);
    assert_eq!((g.coins(), g.buys()), (0, 0));
    let list: BTreeSet<_> = offered(&g.legal()).into_iter().collect();
    assert_eq!(list, [None, Some("Smithy"), Some("Village")].into_iter().collect());
    let mut none = g;
    none.step(Choice::Stop);
    assert_eq!(none.size(Loc::Hand(P0)), 3);
    g.step(card(id::SMITHY));
    assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::SMITHY), g.played(id::SMITHY)), (8, 1, 2));
    let g = drilled(&["Smithy"], &[], &[id::SILVER], &COPPERS);
    assert_eq!(own(&g), []);
}

/// Buys and coins it gives are used at once; it may be bought again.
#[test]
fn practice_with_festival_then_again() {
    let mut g = drilled(&["Festival", "Smithy"], &[], &[id::FESTIVAL, id::SMITHY, id::SMITHY], &COPPERS);
    g.step(card(id::FESTIVAL));
    assert_eq!((g.coins(), g.buys(), g.actions()), (4, 2, 5));
    g.step(card(DRILL));
    g.step(card(id::SMITHY));
    assert_eq!((g.coins(), g.buys(), g.size(Loc::Hand(P0))), (1, 1, 7));
    assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Buy)), "no Treasure after an Event");
}

#[test]
fn practice_with_an_attack_is_answered_at_each_play() {
    let mut g = buying(&["Witch", "Moat"], &["Practice"], &[id::WITCH], &COPPERS, 3, 1);
    g.arrange(P1, &[id::MOAT, id::COPPER], &COPPERS, &[], &[]);
    g.step(card(DRILL));
    g.step(card(id::WITCH));
    assert_eq!(g.asks().map(|a| a.0), Some(P1));
    g.step(card(id::MOAT));
    while g.asks().is_some_and(|a| a.0 == P1) && g.size(Loc::Hand(P0)) == 0 {
        g.step(Choice::Stop);
    }
    assert_eq!((curses(&g, P1), g.size(Loc::Hand(P0)), g.asks().map(|a| a.0)), (0, 2, Some(P1)), "asked again");
    g.step(Choice::Stop);
    assert_eq!((curses(&g, P1), g.size(Loc::Hand(P0))), (1, 4));
}

/// Both plays of a Duration give their later part, and the card stays once.
#[test]
fn practice_with_a_duration() {
    let mut g = drilled(&["Fishing Village", "Caravan"], &[], &[id::CARAVAN], &COPPERS);
    g.step(card(id::CARAVAN));
    assert_eq!(g.size(Loc::Hand(P0)), 2);
    g.next_turn();
    assert_eq!(g.count(Loc::InPlay(P0), id::CARAVAN), 1);
    g.arrange(P0, &[], &COPPERS, &[], &[]);
    g.next_turn();
    settle(&mut g);
    assert_eq!(g.turn().0, P0);
    assert_eq!(g.size(Loc::Hand(P0)), 2, "one card for each play");
    g.next_turn();
    assert_eq!(g.count(Loc::Discard(P0), id::CARAVAN), 1);
}

/// A card that leaves play on the first play is played again all the same.
#[test]
fn practice_with_cards_that_leave_play() {
    let mut g = drilled(&["Island"], &[], &[id::ISLAND, id::ESTATE, id::CURSE], &COPPERS);
    g.step(card(id::ISLAND));
    g.step(card(id::ESTATE));
    if asked_by(&g, id::ISLAND) {
        g.step(card(id::CURSE));
    }
    let mat = [id::ISLAND, id::ESTATE, id::CURSE].map(|c| g.count(Loc::IslandMat(P0), c));
    assert_eq!(mat, [1, 1, 1]);

    let mut g = drilled(&["Snake Witch"], &[], &[WITCH, id::ESTATE], &[id::GOLD, id::SILVER]);
    let before = pile(&g, WITCH);
    g.step(card(WITCH));
    yes(&mut g);
    assert_eq!((pile(&g, WITCH), curses(&g, P1), g.size(Loc::Hand(P0))), (before + 1, 1, 3));

    let mut g = drilled(&["Smithy"], &["Way of the Horse"], &[id::SMITHY, id::SMITHY], &COPPERS);
    let before = pile(&g, id::SMITHY);
    g.step(card(id::SMITHY));
    g.step(card(id::WAY_OF_THE_HORSE));
    assert_eq!((pile(&g, id::SMITHY), g.size(Loc::Hand(P0))), (before + 1, 3));
    g.step(Choice::Stop);
    assert_eq!((pile(&g, id::SMITHY), g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::SMITHY)), (before + 1, 6, 1));
}

#[test]
fn practice_with_a_command_card_a_throne_room_and_an_estate() {
    let mut g = drilled(&["Overlord", "Smithy", "Village"], &[], &[id::OVERLORD], &COPPERS);
    g.step(card(id::OVERLORD));
    g.step(card(id::SMITHY));
    g.step(card(id::VILLAGE));
    assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (4, 3), "each play picks its own card");

    let mut g =
        drilled(&["Throne Room", "Smithy", "Village"], &[], &[id::THRONE_ROOM, id::SMITHY, id::VILLAGE], &COPPERS);
    g.step(card(id::THRONE_ROOM));
    g.step(card(id::VILLAGE));
    g.step(card(id::SMITHY));
    assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (8, 5));

    let mut g = buying(&["Smithy"], &["Practice", "Inheritance"], &[id::ESTATE], &COPPERS, 3, 1);
    g.set_heir(P0, id::SMITHY);
    g.step(card(DRILL));
    g.step(card(id::ESTATE));
    assert_eq!(g.size(Loc::Hand(P0)), 6);
}

/// A Way for either play, or both, or neither.
#[test]
fn practice_with_a_way_for_one_play() {
    let ox = card(id::WAY_OF_THE_OX);
    for (ways, hand, actions) in
        [([ox, Choice::Stop], 3, 3), ([Choice::Stop, ox], 3, 3), ([ox, ox], 0, 5), ([Choice::Stop, Choice::Stop], 6, 1)]
    {
        let mut g = drilled(&["Smithy"], &["Way of the Ox"], &[id::SMITHY], &COPPERS);
        g.step(card(id::SMITHY));
        for w in ways {
            g.step(w);
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (hand, actions), "{ways:?}");
    }
}

/// A Carriage answers each of the plays: with two of them, four plays.
#[test]
fn practice_with_royal_carriages() {
    let mut g = buying(&["Smithy", "Royal Carriage"], &["Practice"], &[id::SMITHY], &[id::COPPER; 20], 3, 1);
    g.to_mat(P0, id::ROYAL_CARRIAGE);
    g.to_mat(P0, id::ROYAL_CARRIAGE);
    g.step(card(DRILL));
    g.step(card(id::SMITHY));
    assert_eq!(g.size(Loc::Hand(P0)), 3, "a window after the first play");
    g.step(card(id::ROYAL_CARRIAGE));
    assert_eq!(g.size(Loc::Hand(P0)), 6);
    g.step(Choice::Stop);
    assert_eq!(g.size(Loc::Hand(P0)), 9);
    g.step(card(id::ROYAL_CARRIAGE));
    assert_eq!(g.size(Loc::Hand(P0)), 12);
}

#[test]
fn practice_with_the_cards_that_listen_and_with_debt() {
    let mut g = drilled(&["Galleria"], &[], &[GALLERIA], &COPPERS);
    g.set_buys(1);
    g.step(card(GALLERIA));
    assert_eq!(g.coins(), 6);
    take(&mut g, id::SILVER);
    assert_eq!((g.coins(), g.buys()), (3, 2));

    let mut g = drilled(&["Litter"], &[], &[id::LITTER], &COPPERS);
    g.set_buys(1);
    g.step(card(id::LITTER));
    g.add_coins(2);
    assert_eq!((g.debt(P0), g.legal()), (2, vec![Choice::Stop, Choice::PAY_DEBT]));

    let mut g = drilled(&["Change"], &[], &[id::CHANGE, id::ESTATE], &COPPERS);
    g.step(card(id::CHANGE));
    g.step(card(id::ESTATE));
    g.step(card(id::SILVER));
    assert_eq!((g.debt(P0), g.coins()), (1, 3), "the second play finds the Debt");
}

#[test]
fn practice_in_a_possessed_turn() {
    let k = crate::setup::Kingdom::from_names(&["Smithy", "Possession"], &["Practice"]).expect("a kingdom");
    let mut g = Game::of(k, Rules { auto_single: false }, 17);
    g.arrange(P0, &[id::POSSESSION], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::POSSESSION);
    g.next_turn();
    g.arrange(P1, &[id::SMITHY, id::ESTATE], &COPPERS, &[], &[]);
    g.until(P1, Phase::Buy);
    g.add_coins(3);
    g.step(card(DRILL));
    assert_eq!(g.actor(), Some(P0));
    g.step(card(id::SMITHY));
    assert_eq!(g.size(Loc::Hand(P1)), 7);
}

// Reckless, Coffers and the setup

/// A Reckless pile's instructions are followed twice at each play.
#[test]
fn reckless_follows_the_listeners_and_the_witch_twice() {
    let play = |c: CardId, held: &[CardId]| {
        let mut g = Game::traits(&[c.name()], &["Reckless"], &[("Reckless", c.name())]);
        g.ask_everything();
        g.arrange(P0, &[&[c], held].concat(), &[id::SILVER, id::ESTATE], &[], &[]);
        g.action_phase();
        g.play(c);
        g
    };
    let mut g = play(GALLERIA, &[]);
    assert_eq!(g.coins(), 6);
    g.until(P0, Phase::Buy);
    take(&mut g, id::SILVER);
    assert_eq!(g.buys(), 2);
    let mut g = play(KEEPER, &[]);
    g.until(P0, Phase::Buy);
    g.add_coins(5);
    take(&mut g, id::DUCHY);
    assert_eq!(g.vp_tokens(), [2, 0]);
    let g = play(id::LITTER, &[]);
    assert_eq!((g.debt(P0), g.actions()), (2, 4));
    let mut g = play(WITCH, &[id::GOLD]);
    let before = pile(&g, WITCH);
    yes(&mut g);
    assert!(!asked_by(&g, WITCH));
    assert_eq!((curses(&g, P1), pile(&g, WITCH), g.size(Loc::Hand(P0)), g.actions()), (1, before + 1, 3, 2));
}

/// A Coffers spent while the number is asked is a coin to pay with; one spent before Change reads
/// the Debt pays it.
#[test]
fn coffers_pay_for_asceticism_and_for_change() {
    let mut g = buying(&["Village"], &EVENTS, &[id::ESTATE, id::CURSE], &COPPERS, 3, 1);
    g.set_tokens(P0, 1, 0, 0);
    g.step(card(id::ASCETICISM));
    g.step(Choice::SPEND_COFFERS);
    assert!(g.every_end(Asker::Card(id::ASCETICISM)).iter().any(|g| g.coins() == 0 && g.size(Loc::Hand(P0)) == 0));

    let mut g = ready(&["Change"], &[], &[id::CHANGE, id::ESTATE], &COPPERS);
    g.set_debt(P0, 1);
    g.set_tokens(P0, 1, 0, 0);
    g.play(id::CHANGE);
    g.step(Choice::SPEND_COFFERS);
    g.step(Choice::PAY_DEBT);
    if g.legal().contains(&Choice::Stop) {
        g.step(Choice::Stop);
    }
    assert_eq!((g.debt(P0), asked_by(&g, id::CHANGE)), (0, true));
}

/// Refused only where a Duration that Practice plays twice could go back to its pile.
#[test]
fn practice_is_refused_beside_a_way_only_with_an_action_duration() {
    use crate::setup::Kingdom;
    for (pile, way, ok) in [
        ("Caravan", "Way of the Horse", false),
        ("Caravan", "Way of the Butterfly", false),
        ("Caravan", "Way of the Ox", true),
        ("Smithy", "Way of the Horse", true),
        ("Astrolabe", "Way of the Horse", true),
    ] {
        assert_eq!(Kingdom::from_names(&[pile], &[way, "Practice"]).is_ok(), ok, "{pile} {way}");
        assert_eq!(Kingdom::from_names(&[pile], &["Practice", way]).is_ok(), ok, "{pile} {way}");
        assert!(Kingdom::from_names(&[pile], &[way, "Credit"]).is_ok());
    }
}

// The self-check's records beside these cards

/// The self-check over `g` with `script`, then Stop or the first choice until the turn ends.
fn judged(mut g: Game, script: &[Choice]) -> Option<String> {
    let most = usize::MAX;
    let mut game = super::Game::of(&g.s, (most, most, most), super::CHECKS);
    game.failure = None; // the arranged cards are not those a game starts with
    let (mut steps, mut left, turn) = (crate::frame::Steps::measuring(), script.iter(), g.s.turn.number);
    while game.failure.is_none() && g.s.turn.number == turn && g.s.result.is_none() {
        let legal = g.legal();
        let c = match left.next() {
            Some(&c) => c,
            None if legal.contains(&Choice::Stop) => Choice::Stop,
            None => legal[0],
        };
        assert!(legal.contains(&c), "{c:?} of {script:?} is not offered: {legal:?}");
        game.step(&mut g.s, c, &mut g.rng, &mut steps);
    }
    game.failure.clone().map(|f| f.1).or_else(|| game.trash_differs(&g.s))
}

/// An effect that gains more than one card, with a decision between the gains.
#[test]
fn the_records_follow_a_galleria_through_every_effect_of_several_gains() {
    let piles = ["Galleria", "Smithy", "Village", "Engineer", "Festival"];
    let c = card;
    let mut wrong = Vec::new();
    for (event, coins, script) in [
        ("Gather", 7, vec![c(id::GATHER), c(id::VILLAGE), c(id::FESTIVAL)]),
        ("Ball", 5, vec![c(id::BALL), c(id::SILVER), c(id::SMITHY)]),
        ("Demand", 5, vec![c(id::DEMAND), c(id::VILLAGE)]),
        ("Banquet", 3, vec![c(id::BANQUET), c(id::SILVER)]),
        ("Populate", 10, vec![c(id::POPULATE)]),
        ("Alliance", 10, vec![c(id::ALLIANCE)]),
        ("Credit", 2, vec![c(id::CREDIT), c(id::SMITHY)]),
    ] {
        let mut g = Game::traits(&piles, &[event], &[]);
        g.arrange(P0, &[GALLERIA, id::GOLD, id::GOLD, id::GOLD], &COPPERS, &[], &[]);
        g.action_phase();
        g.set_buys(3);
        g.add_coins(coins);
        let script = [&[card(GALLERIA), Choice::Stop][..], &script].concat();
        wrong.extend(judged(g, &script).map(|w| (event, w)));
    }
    assert_eq!(wrong, []);
}

/// Another player's sample of the paused question offers the return only to a hand with no name
/// twice.
#[test]
fn a_sample_of_the_snake_witch_question_offers_no_return_against_the_rule() {
    let mut g = Game::new(&NEST);
    g.arrange(P0, &[WITCH, id::GOLD, id::ESTATE], &[id::SILVER], &COPPERS, &[]);
    g.action_phase();
    g.play(WITCH);
    assert!(asked_by(&g, WITCH));
    let seen = g.s.observe(P1);
    let mut rng = crate::chance::Rng::new(5);
    let mut against = 0;
    for _ in 0..200 {
        let s = seen.determinize(&mut rng);
        let distinct = u16::from(s.names(Loc::Hand(P0))) == s.size(Loc::Hand(P0));
        against += u32::from(!distinct && s.legal().as_slice().iter().any(|&c| c != Choice::Stop));
    }
    assert_eq!(against, 0, "of 200 samples that let a hand with a name twice go back");
}
