//! Scenes of the Allies written from the rule documents alone (`docs/rules/cards/allies.md`).

use super::kit::*;
use crate::observe::Zone;
use crate::setup::{Kingdom, SetupError};

const CAVE: CardId = id::CAVE_DWELLERS;
const CIRCLE: CardId = id::CIRCLE_OF_WITCHES;
const HAVEN: CardId = id::COASTAL_HAVEN;
const LODGE: CardId = id::TRAPPERS_LODGE;
const LIAISON: CardId = id::UNDERLING;
const MINUS_CARD: u8 = crate::state::Tokens::MINUS_CARD;

fn game(ally: CardId, piles: &[&str]) -> Game {
    let k = Kingdom::from_names(&[&["Underling"], piles].concat(), &[ally.name()]).expect("a kingdom");
    Game::of(k, Rules::default(), 17)
}

/// `ally` in play, P0 with `favors` and `hand` over `top`, at its Action phase; P1 has none.
fn ready(ally: CardId, piles: &[&str], favors: u16, hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = game(ally, piles);
    if g.legal().contains(&card(ally)) {
        g.step(Choice::Stop);
    }
    g.set_favors(P0, favors);
    g.set_favors(P1, 0);
    g.arrange(P0, hand, top, &[], &[]);
    g.arrange(P1, &[id::COPPER; 2], &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g
}

fn has(g: &Game, c: CardId) -> bool {
    g.legal().contains(&card(c))
}

fn curses(g: &Game, p: Player) -> u8 {
    g.count(Loc::Discard(p), id::CURSE)
}

/// P1's turn under P0's Possession, with `ally`: P1 holds `hand` over `top` and `favors[1]`.
fn owned_turn(ally: CardId, piles: &[&str], favors: [u16; 2], hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = ready(ally, &[piles, &["Possession"]].concat(), 0, &[id::POSSESSION], &[id::COPPER; 12]);
    g.play(id::POSSESSION);
    g.set_favors(P0, 0);
    g.next_turn();
    assert_eq!(g.turn().1, TurnKind::Possessed);
    g.arrange(P1, hand, top, &[], &[]);
    g.set_favors(P0, favors[0]);
    g.set_favors(P1, favors[1]);
    g.action_phase();
    g
}

/// P0's second turn at its first decision, which began with `hand` over `top` and `favors`. The
/// setup `before` runs in P1's turn before it.
fn start(
    ally: CardId,
    piles: &[&str],
    favors: u16,
    hand: &[CardId],
    top: &[CardId],
    before: impl FnOnce(&mut Game),
) -> Game {
    let mut g = ready(ally, piles, 0, &[], &[id::COPPER; 6]);
    before(&mut g);
    g.next_turn();
    assert_eq!(g.turn().0, P1);
    g.arrange(P0, hand, top, &[], &[]);
    g.set_favors(P0, favors);
    g.next_turn();
    assert_eq!(g.turn().0, P0);
    g
}

/// One use of Cave Dwellers, in the window or as a repeat, that discards `x`.
fn dwell(g: &mut Game, x: CardId) {
    g.step(if has(g, CAVE) { card(CAVE) } else { Choice::Mode(0) });
    if g.asks().map(|a| a.1) == Some(Asker::Card(CAVE)) && has(g, x) {
        g.step(card(x));
    }
}

fn hand_of(g: &Game, p: Player, c: CardId) -> u8 {
    g.count(Loc::Hand(p), c)
}

/// The first turn of each player offers it, with the Favor each starts with.
#[test]
fn cave_dwellers_in_the_first_turn_of_each_player() {
    let mut g = game(CAVE, &[]);
    assert_eq!(g.favors(), [1, 1]);
    assert_eq!((g.turn().0, g.asks().map(|a| a.1)), (P0, Some(Asker::Turn(Phase::Start))));
    assert_eq!(g.legal(), [Choice::Stop, card(CAVE)]);
    g.next_turn();
    assert_eq!((g.turn().0, g.legal()), (P1, vec![Choice::Stop, card(CAVE)]));
    dwell(&mut g, id::COPPER);
    assert_eq!(g.favors(), [1, 0]);
    assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Deck(P1)), g.size(Loc::Discard(P1))), (5, 4, 1));
}

/// One Favor each time, each discard before its draw, as often as there are Favors.
#[test]
fn cave_dwellers_repeats_while_favors_last_and_draws_what_the_last_use_did_not_see() {
    let mut g = start(CAVE, &[], 2, &[id::ESTATE, id::ESTATE], &[id::SILVER, id::GOLD, id::COPPER], |_| {});
    dwell(&mut g, id::ESTATE);
    assert_eq!([id::ESTATE, id::SILVER].map(|c| hand_of(&g, P0, c)), [1, 1]);
    dwell(&mut g, id::SILVER);
    assert_eq!([id::ESTATE, id::GOLD].map(|c| hand_of(&g, P0, c)), [1, 1]);
    assert_eq!((g.favors(), g.top_of_discard(P0)), ([0, 0], Some(id::SILVER)));
    assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(CAVE)), "no Favor, no question");
}

/// Without a Favor nothing is asked, and the other player's Favors do not count.
#[test]
fn cave_dwellers_unpaid_is_not_offered() {
    let mut g = ready(CAVE, &["Caravan"], 0, &[id::CARAVAN], &[id::COPPER; 12]);
    g.play(id::CARAVAN);
    g.next_turn();
    g.set_favors(P1, 0);
    g.next_turn();
    assert_ne!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Start)));
    assert_eq!(g.size(Loc::Hand(P0)), 6);
    let mut g = ready(CAVE, &[], 0, &[], &[id::COPPER; 6]);
    g.next_turn();
    g.set_favors(P1, 4);
    g.next_turn();
    assert!(!has(&g, CAVE));
}

/// With no card in hand it draws all the same; with nothing anywhere the Favor is spent.
#[test]
fn cave_dwellers_with_empty_zones() {
    let mut g = start(CAVE, &[], 1, &[], &[id::GOLD], |_| {});
    g.step(card(CAVE));
    assert_eq!((hand_of(&g, P0, id::GOLD), g.favors()[0]), (1, 0));
    let mut g = start(CAVE, &[], 1, &[], &[], |_| {});
    g.step(card(CAVE));
    assert_eq!((g.size(Loc::Hand(P0)), g.favors()[0]), (0, 0));
    // The card discarded is the one the shuffle brings back.
    let mut g = start(CAVE, &[], 1, &[id::GOLD], &[], |_| {});
    g.step(card(CAVE));
    assert_eq!((hand_of(&g, P0, id::GOLD), g.size(Loc::Discard(P0)), g.favors()[0]), (1, 0, 0));
}

/// The -1 Card token takes the draw, not the discard.
#[test]
fn cave_dwellers_with_the_minus_card_token() {
    let mut g = start(CAVE, &[], 2, &[id::ESTATE, id::ESTATE], &[id::GOLD, id::SILVER], |_| {});
    g.set_tokens(P0, 0, 0, MINUS_CARD);
    dwell(&mut g, id::ESTATE);
    assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.tokens(P0).2), (1, 1, 0));
    dwell(&mut g, id::ESTATE);
    assert_eq!((hand_of(&g, P0, id::GOLD), g.size(Loc::Discard(P0))), (1, 2));
}

/// The owner orders it among a Duration, a Project and a card on the mat, and each acts once.
#[test]
fn cave_dwellers_beside_a_duration_a_project_and_a_card_on_the_mat() {
    let build = || {
        let k = Kingdom::from_names(&["Underling", "Caravan", "Ratcatcher"], &["Cave Dwellers", "Barracks"]);
        let mut g = Game::of(k.expect("a kingdom"), Rules::default(), 17);
        g.step(Choice::Stop);
        g.set_favors(P0, 0);
        g.set_favors(P1, 0);
        g.arrange(P0, &[id::CARAVAN], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::CARAVAN);
        g.next_turn();
        g.own(P0, id::BARRACKS);
        g.to_mat(P0, id::RATCATCHER);
        g.arrange(P0, &[id::ESTATE], &[id::SILVER, id::GOLD, id::COPPER], &[], &[]);
        g.set_favors(P0, 3);
        g.next_turn();
        g
    };
    let g = build();
    let mut all = g.legal();
    all.sort_by_key(|c| format!("{c:?}"));
    let mut want = [CAVE, id::CARAVAN, id::BARRACKS, id::RATCATCHER].map(card).to_vec();
    want.sort_by_key(|c| format!("{c:?}"));
    assert_eq!(all, want, "the required ones leave no Stop");

    // The Estate goes first, and the Caravan draws the second card.
    let mut g = build();
    dwell(&mut g, id::ESTATE);
    g.step(Choice::Stop);
    assert!(!has(&g, CAVE), "one use of the ability a turn");
    g.step(card(id::CARAVAN));
    assert_eq!([id::SILVER, id::GOLD, id::ESTATE].map(|c| hand_of(&g, P0, c)), [1, 1, 0]);
    g.step(card(id::BARRACKS));
    assert_eq!((g.actions(), g.favors()[0]), (2, 2));
    assert_eq!(g.legal(), [Choice::Stop, card(id::RATCATCHER)]);

    // The Caravan first: its card may be the one discarded.
    let mut g = build();
    g.step(card(id::CARAVAN));
    dwell(&mut g, id::SILVER);
    assert_eq!([id::SILVER, id::GOLD, id::ESTATE].map(|c| hand_of(&g, P0, c)), [0, 1, 1]);
}

/// A Tunnel it discards gives its Gold before the draw, which may shuffle it in.
#[test]
fn cave_dwellers_discards_a_tunnel() {
    let mut g = start(CAVE, &["Tunnel"], 1, &[id::TUNNEL], &[], |_| {});
    g.step(card(CAVE));
    assert!(has(&g, id::TUNNEL), "{:?} {:?}", g.asks(), g.legal());
    assert_eq!(g.size(Loc::Hand(P0)), 0, "nothing drawn yet");
    g.step(card(id::TUNNEL));
    assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (1, 1, 0));
}

/// An Outpost turn and a possessed turn start as any other. In the possessed turn the possessor
/// decides, over the possessed player's Favors and cards.
#[test]
fn cave_dwellers_at_the_start_of_extra_turns() {
    let mut g = ready(CAVE, &["Outpost"], 1, &[id::OUTPOST], &[id::COPPER; 12]);
    g.play(id::OUTPOST);
    g.next_turn();
    assert_eq!((g.turn().1, g.legal()), (TurnKind::Outpost, vec![Choice::Stop, card(CAVE)]));

    let mut g = ready(CAVE, &["Possession"], 4, &[id::POSSESSION], &[id::COPPER; 12]);
    g.play(id::POSSESSION);
    g.next_turn();
    assert_eq!(g.turn().1, TurnKind::Possessed);
    assert!(!has(&g, CAVE), "the possessor's own Favors pay for nothing here");

    let mut g = ready(CAVE, &["Possession"], 0, &[id::POSSESSION], &[id::COPPER; 12]);
    g.play(id::POSSESSION);
    g.arrange(P1, &[id::ESTATE], &[id::GOLD, id::COPPER], &[], &[]);
    g.set_favors(P1, 1);
    g.next_turn();
    assert_eq!((g.turn().1, g.actor(), has(&g, CAVE)), (TurnKind::Possessed, Some(P0), true));
    g.step(card(CAVE));
    assert_eq!((g.favors(), hand_of(&g, P1, id::GOLD)), ([0, 0], 1));
    assert_eq!(g.seen(P0, Loc::Hand(P1), id::GOLD), 1);
}

/// The other player sees the card discarded and not the card drawn.
#[test]
fn cave_dwellers_shows_the_discard_and_hides_the_draw() {
    let build = |x, y| {
        start(CAVE, &[], 1, &[id::ESTATE, x], &[y, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER], |_| {})
    };
    let [a, b] = [build(id::GOLD, id::SILVER), build(id::SILVER, id::GOLD)];
    let mut one = a;
    dwell(&mut one, id::ESTATE);
    assert_eq!(one.seen(P1, Loc::Discard(P0), id::ESTATE), 1);
    alike(P1, [a, b], 3, playing(&[CAVE, id::ESTATE]));
}

/// The Favor of the play itself pays, one short of three does not, and no other card is heard.
#[test]
fn circle_of_witches_hears_a_liaison_alone() {
    for (favors, offered) in [(1, false), (2, true)] {
        let mut g = ready(CIRCLE, &["Village"], favors, &[LIAISON, id::VILLAGE], &[id::COPPER; 6]);
        g.play(LIAISON);
        assert_eq!(has(&g, CIRCLE), offered, "{favors}");
        if offered {
            assert_eq!(g.legal(), [Choice::Stop, card(CIRCLE)]);
            g.step(card(CIRCLE));
            assert_eq!((g.favors()[0], curses(&g, P1), curses(&g, P0)), (0, 1, 0));
        }
    }
    let mut g = ready(CIRCLE, &["Village"], 9, &[id::VILLAGE, id::COPPER], &[id::COPPER; 6]);
    g.play(id::VILLAGE);
    assert!(!has(&g, CIRCLE));
}

/// Once for one play, however many Favors are left, and declined it costs nothing.
#[test]
fn circle_of_witches_acts_once_for_one_play() {
    let mut g = ready(CIRCLE, &[], 8, &[LIAISON, LIAISON], &[id::COPPER; 6]);
    g.play(LIAISON);
    g.step(card(CIRCLE));
    assert_eq!((has(&g, CIRCLE), g.favors()[0], curses(&g, P1)), (false, 6, 1));
    g.play(LIAISON);
    g.step(Choice::Stop);
    assert_eq!((g.favors()[0], curses(&g, P1)), (7, 1));
}

/// Throne Room and King's Court are no Liaison; each play they make is heard, after it is done.
#[test]
fn circle_of_witches_hears_each_play_of_a_thrones_underling() {
    for (by, plays) in [(id::THRONE_ROOM, 2), (id::KINGS_COURT, 3)] {
        let mut g = ready(CIRCLE, &["Throne Room", "King's Court"], 5, &[by, LIAISON], &[id::COPPER; 8]);
        g.play(by);
        if has(&g, LIAISON) && g.favors()[0] == 5 {
            g.step(card(LIAISON));
        }
        for n in 1..=plays {
            // 5 + 1 - 3 = 3, 3 + 1 - 3 = 1, 1 + 1 = 2: the third play cannot pay.
            assert_eq!((has(&g, CIRCLE), g.played(LIAISON)), (n < 3, n), "{by:?} {n}");
            if n < 3 {
                g.step(card(CIRCLE));
            }
        }
        assert_eq!((curses(&g, P1), g.favors()[0]), (2, if plays == 3 { 2 } else { 1 }), "{by:?}");
        assert!(!has(&g, CIRCLE));
    }
}

/// Q-0215: a play that does not follow the card's instructions is a play of a Liaison too, though
/// it brings no Favor.
#[test]
fn circle_of_witches_hears_a_way() {
    for way in [id::WAY_OF_THE_SHEEP, id::WAY_OF_THE_BUTTERFLY] {
        let k = Kingdom::from_names(&["Underling", "Smithy"], &[way.name(), "Circle of Witches"]);
        let mut g = Game::of(k.expect("a kingdom"), Rules::default(), 17);
        g.set_favors(P0, 3);
        g.arrange(P0, &[LIAISON], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(LIAISON);
        g.step(card(way));
        while !has(&g, CIRCLE) && g.asks().map(|a| a.1) == Some(Asker::Card(way)) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!((has(&g, CIRCLE), g.favors()[0]), (true, 3), "{way:?} {:?} {:?}", g.asks(), g.legal());
        g.step(card(CIRCLE));
        assert_eq!((curses(&g, P1), has(&g, CIRCLE)), (1, false));
    }
}

/// Reckless follows the instructions twice in one play: two Favors and one use.
#[test]
fn circle_of_witches_and_a_reckless_underling() {
    let k = Kingdom::from_names(&["Underling"], &["Circle of Witches"]);
    let k = k.and_then(|k| k.with_trait("Reckless", "Underling")).expect("a kingdom");
    let mut g = Game::of(k, Rules::default(), 17);
    g.set_favors(P0, 4);
    g.arrange(P0, &[LIAISON], &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g.play(LIAISON);
    assert_eq!((g.favors()[0], has(&g, CIRCLE)), (6, true));
    g.step(card(CIRCLE));
    assert_eq!((g.favors()[0], has(&g, CIRCLE)), (3, false));
}

/// An Underling played where it lies is a play of a Liaison; the card that played it is not one.
#[test]
fn circle_of_witches_and_an_underling_played_in_the_supply() {
    for host in [Host::Overlord, Host::Misfits, Host::Estate] {
        let mut g = hosted_after(&[], host, LIAISON, &[id::COPPER], &[], |g| g.set_favors(P0, 5));
        assert_eq!((g.favors()[0], g.actions(), g.size(Loc::Hand(P0))), (6, 1, 2), "{host:?}");
        assert!(has(&g, CIRCLE), "{host:?} {:?}", g.legal());
        g.step(card(CIRCLE));
        assert_eq!((has(&g, CIRCLE), g.favors()[0], curses(&g, P1)), (false, 3, 1), "{host:?}");
    }
}

/// The set-aside card of the Mouse is a Liaison of the game: an Ally, the Favors, and its play is
/// heard, once.
#[test]
fn circle_of_witches_and_an_underling_set_aside_for_the_mouse() {
    let k = Kingdom::from_names(&["Village"], &["Way of the Mouse", "Circle of Witches"]);
    let k = k.and_then(|k| k.with_mouse("Underling")).expect("a kingdom");
    let mut g = Game::of(k, Rules::default(), 17);
    assert_eq!(g.favors(), [1, 1]);
    g.set_favors(P0, 5);
    g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g.play(id::VILLAGE);
    g.step(card(id::WAY_OF_THE_MOUSE));
    assert_eq!((g.favors()[0], has(&g, CIRCLE)), (6, true));
    g.step(card(CIRCLE));
    assert_eq!((g.favors()[0], has(&g, CIRCLE), curses(&g, P1)), (3, false, 1));
}

/// The Curse meets the other player's Watchtower, and no Moat: it is no Attack. With no Curse
/// left the Favors are spent for nothing.
#[test]
fn circle_of_witches_against_a_hand_that_reacts_and_an_empty_pile() {
    let mut g = ready(CIRCLE, &["Moat", "Watchtower"], 5, &[LIAISON, LIAISON], &[id::COPPER; 6]);
    g.arrange(P1, &[id::MOAT, id::WATCHTOWER], &[id::COPPER; 6], &[], &[]);
    g.play(LIAISON);
    assert_eq!(g.actor(), Some(P0), "no window for the Moat");
    g.step(card(CIRCLE));
    assert_eq!((g.actor(), has(&g, id::WATCHTOWER), has(&g, id::MOAT)), (Some(P1), true, false));
    g.step(Choice::Stop);
    if g.actor() == Some(P1) {
        g.step(Choice::Stop);
    }
    assert_eq!((g.actor(), curses(&g, P1)), (Some(P0), 1));

    let mut g = ready(CIRCLE, &[], 5, &[LIAISON], &[id::COPPER; 6]);
    let left = g.count(Loc::Supply, id::CURSE);
    g.drain(id::CURSE, left);
    g.play(LIAISON);
    g.step(card(CIRCLE));
    assert_eq!((g.favors()[0], curses(&g, P1)), (3, 0));
}

/// In a possessed turn the possessed player's Favors pay, the possessor decides, and the other
/// player is the possessor, who gains the Curse.
#[test]
fn circle_of_witches_in_a_possessed_turn_curses_the_possessor() {
    let mut g = owned_turn(CIRCLE, &[], [9, 1], &[LIAISON], &[id::COPPER; 8]);
    g.play(LIAISON);
    assert_eq!((g.favors(), has(&g, CIRCLE)), ([9, 2], false), "the Favor went to the possessed player");
    let mut g = owned_turn(CIRCLE, &[], [9, 2], &[LIAISON], &[id::COPPER; 8]);
    g.play(LIAISON);
    assert_eq!((g.actor(), has(&g, CIRCLE)), (Some(P0), true));
    g.step(card(CIRCLE));
    assert_eq!((g.favors(), curses(&g, P0), curses(&g, P1)), ([9, 0], 1, 0));
}

/// A purchase waits for the choice; the card taken is on top of the deck and next turn's hand
/// has it. Declined, the Favor stays.
#[test]
fn trappers_lodge_on_a_purchase() {
    for take in [true, false] {
        let mut g = ready(LODGE, &[], 3, &[id::GOLD], &[id::COPPER; 6]);
        g.set_buys(2);
        g.step(Choice::Mode(0));
        g.step(card(id::SILVER));
        assert_eq!((g.legal(), g.top_of_discard(P0)), (vec![Choice::Stop, card(LODGE)], Some(id::SILVER)));
        g.step(if take { card(LODGE) } else { Choice::Stop });
        assert!(!has(&g, LODGE), "once for one gain");
        assert_eq!((g.favors()[0], g.size(Loc::Deck(P0))), if take { (2, 7) } else { (3, 6) });
        assert_eq!(g.size(Loc::Discard(P0)), if take { 0 } else { 1 });
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::SILVER), u8::from(take));
        g.next_turn();
        assert_eq!(hand_of(&g, P0, id::SILVER), u8::from(take));
    }
}

/// An empty deck is not shuffled: the card is all of it.
#[test]
fn trappers_lodge_over_an_empty_deck() {
    let mut g = ready(LODGE, &[], 1, &[id::GOLD], &[]);
    g.set_buys(2);
    g.arrange(P0, &[id::GOLD], &[], &[], &[id::ESTATE, id::ESTATE]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.step(Choice::Mode(0));
    g.step(card(id::SILVER));
    g.step(card(LODGE));
    assert_eq!((g.count(Loc::Deck(P0), id::SILVER), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (1, 1, 2));
}

/// The gainer pays, in the other player's turn too, and the player of the turn is not asked.
#[test]
fn trappers_lodge_in_the_other_player_s_turn() {
    let mut g = ready(LODGE, &["Witch"], 5, &[id::WITCH], &[id::COPPER; 6]);
    g.set_favors(P1, 1);
    g.play(id::WITCH);
    assert_eq!((g.actor(), g.legal()), (Some(P1), vec![Choice::Stop, card(LODGE)]));
    g.step(card(LODGE));
    assert_eq!((g.favors(), g.count(Loc::Deck(P1), id::CURSE), g.actor()), ([5, 0], 1, Some(P0)));
    let mut g = ready(LODGE, &["Witch"], 5, &[id::WITCH], &[id::COPPER; 6]);
    g.play(id::WITCH);
    assert_eq!((g.actor(), curses(&g, P1)), (Some(P0), 1), "no Favor, no question");
}

/// A card gained to the hand goes from there, in sight of both.
#[test]
fn trappers_lodge_takes_a_card_from_the_hand() {
    let mut g = ready(LODGE, &["Artisan"], 1, &[id::ARTISAN, id::COPPER], &[id::COPPER; 6]);
    g.play(id::ARTISAN);
    g.step(card(id::SILVER));
    assert!(has(&g, LODGE), "{:?} {:?}", g.asks(), g.legal());
    g.step(card(LODGE));
    assert_eq!((hand_of(&g, P0, id::SILVER), g.seen(P1, Loc::Deck(P0), id::SILVER)), (0, 1));
}

/// Two effects want the card: the first takes it and the second is not offered.
#[test]
fn trappers_lodge_beside_a_watchtower() {
    let build = || {
        let mut g = ready(LODGE, &["Watchtower"], 2, &[id::GOLD, id::WATCHTOWER], &[id::COPPER; 6]);
        g.set_buys(2);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(card(id::SILVER));
        assert!(has(&g, LODGE) && has(&g, id::WATCHTOWER));
        g
    };
    let mut g = build();
    g.step(card(LODGE));
    assert_eq!((g.asks(), g.favors()[0]), (Some((P0, Asker::Turn(Phase::Buy), 0)), 1));
    let mut g = build();
    g.step(card(id::WATCHTOWER));
    let c = *g.legal().last().expect("a choice of place");
    g.step(c);
    assert_eq!((g.asks(), g.favors()[0]), (Some((P0, Asker::Turn(Phase::Buy), 0)), 2), "{c:?}");
}

/// A Skulk's Gold is a gain of its own. The Skulk under it can still be moved, and the order of
/// the two on the deck is the order of the uses.
#[test]
fn trappers_lodge_on_a_gain_inside_a_gain() {
    for gold_first in [true, false] {
        let mut g = ready(LODGE, &["Skulk"], 2, &[id::GOLD, id::COPPER], &[id::ESTATE; 6]);
        g.set_buys(1);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(card(id::SKULK));
        assert!(has(&g, LODGE) && has(&g, id::SKULK), "{:?} {:?}", g.asks(), g.legal());
        if gold_first {
            g.step(card(id::SKULK));
            assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
            g.step(card(LODGE));
            assert_eq!(g.count(Loc::Deck(P0), id::GOLD), 1);
            g.step(card(LODGE));
        } else {
            g.step(card(LODGE));
            assert_eq!(g.count(Loc::Deck(P0), id::SKULK), 1);
            if has(&g, id::SKULK) {
                g.step(card(id::SKULK));
            }
            g.step(card(LODGE));
        }
        assert_eq!([id::SKULK, id::GOLD].map(|c| g.count(Loc::Deck(P0), c) + hand_of(&g, P0, c)), [1, 1]);
        assert_eq!(g.favors()[0], 0);
    }
}

/// In a possessed turn the possessor gains: its Favors pay and its deck takes the card. The
/// possessed player's Favors do nothing.
#[test]
fn trappers_lodge_in_a_possessed_turn() {
    let mut g = owned_turn(LODGE, &[], [1, 4], &[id::GOLD], &[id::COPPER; 8]);
    g.until(P1, Phase::Treasure);
    g.step(Choice::Mode(0));
    g.step(card(id::SILVER));
    assert_eq!((g.actor(), has(&g, LODGE)), (Some(P0), true));
    g.step(card(LODGE));
    assert_eq!((g.favors(), g.count(Loc::Deck(P0), id::SILVER)), ([0, 4], 1));
    let mut g = owned_turn(LODGE, &[], [0, 4], &[id::GOLD], &[id::COPPER; 8]);
    g.until(P1, Phase::Treasure);
    g.step(Choice::Mode(0));
    g.step(card(id::SILVER));
    assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.favors()), (1, [0, 4]));
    assert_ne!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 1)));
}

/// Keeps `cards` of the hand in the Clean-up that `g` runs into.
fn keep(g: &mut Game, cards: &[CardId]) {
    while !has(g, HAVEN) {
        g.step(Choice::Stop);
    }
    g.step(card(HAVEN));
    for &c in cards {
        if g.asks().map(|a| a.1) == Some(Asker::Card(HAVEN)) {
            g.step(card(c));
        }
    }
    if g.asks().map(|a| a.1) == Some(Asker::Card(HAVEN)) {
        g.step(Choice::Stop);
    }
}

/// Each Favor keeps a card beside the next five, and the cards stay out of the shuffle that the
/// draw needs.
#[test]
fn coastal_haven_keeps_cards_beside_the_next_hand() {
    let mut g = ready(HAVEN, &[], 2, &[id::GOLD, id::GOLD, id::ESTATE], &[id::COPPER; 6]);
    keep(&mut g, &[id::GOLD, id::GOLD]);
    assert_eq!((g.favors()[0], g.size(Loc::Hand(P0)), hand_of(&g, P0, id::GOLD)), (0, 7, 2));
    assert_eq!((g.size(Loc::Discard(P0)), g.top_of_discard(P0)), (1, Some(id::ESTATE)));

    let mut g = ready(HAVEN, &[], 1, &[id::GOLD, id::ESTATE], &[id::COPPER]);
    keep(&mut g, &[id::GOLD]);
    assert_eq!([id::GOLD, id::ESTATE, id::COPPER].map(|c| hand_of(&g, P0, c)), [1, 1, 1]);
    assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (0, 0));
}

/// No more than the hand and no more than the Favors; nothing is asked with no hand or no Favor.
#[test]
fn coastal_haven_is_bounded_by_the_hand_and_the_favors() {
    let mut g = ready(HAVEN, &[], 5, &[id::GOLD, id::ESTATE], &[id::COPPER; 6]);
    keep(&mut g, &[id::GOLD, id::ESTATE]);
    assert_eq!((g.favors()[0], g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (3, 7, 0));
    let mut g = ready(HAVEN, &[], 5, &[id::GOLD, id::ESTATE], &[id::COPPER; 6]);
    keep(&mut g, &[id::ESTATE]);
    assert_eq!((g.favors()[0], hand_of(&g, P0, id::ESTATE), g.size(Loc::Hand(P0))), (4, 1, 6));
    for (favors, hand) in [(0, &[id::GOLD][..]), (3, &[][..])] {
        let mut g = ready(HAVEN, &[], favors, hand, &[id::COPPER; 6]);
        while g.turn().0 == P0 {
            assert!(!has(&g, HAVEN), "{favors} {hand:?}");
            g.step(Choice::Stop);
        }
        assert_eq!((g.favors()[0], g.size(Loc::Hand(P0))), (favors, 5));
    }
}

/// Declined, the hand is discarded and the Favors stay; a kept card may be kept again.
#[test]
fn coastal_haven_declined_and_twice_in_a_row() {
    let mut g = ready(HAVEN, &[], 2, &[id::GOLD], &[id::COPPER; 16]);
    let mut no = g;
    no.next_turn();
    assert_eq!((no.favors()[0], no.size(Loc::Hand(P0)), no.count(Loc::Discard(P0), id::GOLD)), (2, 5, 1));
    keep(&mut g, &[id::GOLD]);
    g.next_turn();
    assert_eq!((g.turn().0, g.size(Loc::Hand(P0))), (P0, 6));
    keep(&mut g, &[id::GOLD]);
    assert_eq!((g.favors()[0], hand_of(&g, P0, id::GOLD), g.size(Loc::Hand(P0))), (0, 1, 6));
}

/// The kept card is beside the three of an Outpost, the six of a Flag, and the four of a -1 Card
/// token.
#[test]
fn coastal_haven_beside_another_number_of_cards() {
    let mut g = ready(HAVEN, &["Outpost"], 1, &[id::OUTPOST, id::GOLD], &[id::COPPER; 12]);
    g.play(id::OUTPOST);
    keep(&mut g, &[id::GOLD]);
    assert_eq!((g.turn().1, g.size(Loc::Hand(P0)), hand_of(&g, P0, id::GOLD)), (TurnKind::Outpost, 4, 1));

    let mut g = ready(HAVEN, &["Flag Bearer"], 1, &[id::GOLD], &[id::COPPER; 12]);
    g.give(P0, crate::ids::Artifact::Flag);
    keep(&mut g, &[id::GOLD]);
    assert_eq!(g.size(Loc::Hand(P0)), 7);

    let mut g = ready(HAVEN, &[], 1, &[id::GOLD], &[id::COPPER; 12]);
    g.set_tokens(P0, 0, 0, MINUS_CARD);
    keep(&mut g, &[id::GOLD]);
    assert_eq!((g.size(Loc::Hand(P0)), g.tokens(P0).2), (5, 0));
}

/// In a possessed turn the possessor chooses, with the possessed player's Favors, and the cards
/// are there in that player's own turn.
#[test]
fn coastal_haven_in_a_possessed_turn() {
    let mut g = owned_turn(HAVEN, &[], [3, 1], &[id::GOLD, id::ESTATE], &[id::COPPER; 12]);
    while !has(&g, HAVEN) {
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.step(Choice::Stop);
    }
    assert_eq!(g.actor(), Some(P0));
    g.step(card(HAVEN));
    g.step(card(id::ESTATE));
    assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));
    assert_eq!((g.favors(), g.size(Loc::Hand(P1)), hand_of(&g, P1, id::ESTATE)), ([3, 0], 6, 1));
}

/// The other player sees how many cards were kept, not which: worlds that keep a different card
/// and draw the other end alike, and the card discarded is no hint.
#[test]
fn coastal_haven_hides_the_card_it_keeps() {
    let build =
        |x, y| ready(HAVEN, &[], 1, &[x, id::ESTATE], &[y, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
    let [mut a, mut b] = [build(id::GOLD, id::SILVER), build(id::SILVER, id::GOLD)];
    keep(&mut a, &[id::GOLD]);
    keep(&mut b, &[id::SILVER]);
    assert_eq!(a.turn().0, P1);
    assert_eq!([id::GOLD, id::SILVER].map(|c| hand_of(&a, P0, c)), [1, 1]);
    assert!(a.s.observe(P1) == b.s.observe(P1), "the kept card shows");
    assert!([id::GOLD, id::SILVER].iter().all(|&c| a.seen(P1, Loc::Hand(P0), c) == 0));
    alike(P1, [a, b], 3, playing(&[]));
}

/// A card the other player knew in the hand stays known while the cards that leave are all seen, and
/// is one of several that may have stayed where they are not.
#[test]
fn coastal_haven_and_a_hand_the_other_player_knows() {
    for (hand, known) in [(&[id::ESTATE][..], 1), (&[id::ESTATE, id::ESTATE, id::DUCHY][..], 0)] {
        let mut g = ready(HAVEN, &["Den of Sin", "Workshop"], 1, hand, &[id::COPPER; 8]);
        g.add_coins(5);
        g.until(P0, Phase::Buy);
        g.step(card(id::DEN_OF_SIN));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::DEN_OF_SIN), 1);
        keep(&mut g, &[id::DEN_OF_SIN]);
        assert_eq!((hand_of(&g, P0, id::DEN_OF_SIN), g.size(Loc::Hand(P0))), (1, 6));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::DEN_OF_SIN), known, "{hand:?}");
    }
}

/// The possessor saw the hand, chose the card that stays in it and sees the next five drawn: in the
/// possessed player's own turn all six are known to the possessor.
#[test]
fn coastal_haven_the_possessor_still_knows_the_card_they_kept() {
    let mut g = ready(HAVEN, &["Possession"], 0, &[id::POSSESSION], &[id::COPPER; 12]);
    g.arrange(P1, &[id::GOLD, id::ESTATE, id::DUCHY], &[id::SILVER; 12], &[], &[]);
    g.set_favors(P1, 1);
    g.play(id::POSSESSION);
    g.next_turn();
    let known = |g: &Game, c: CardId| g.s.observe(P0).known(Zone::Hand(P1), c);
    assert_eq!((g.turn().1, known(&g, id::GOLD)), (TurnKind::Possessed, 1));
    keep(&mut g, &[id::GOLD]);
    assert_eq!((g.turn().0, g.turn().1, g.size(Loc::Hand(P1))), (P1, TurnKind::Normal, 6));
    assert_eq!([id::SILVER, id::GOLD].map(|c| known(&g, c)), [5, 1]);

    // The whole hand stays and nothing is in play: Clean-up has nothing to discard.
    let mut g = ready(HAVEN, &["Possession"], 0, &[id::POSSESSION], &[id::COPPER; 12]);
    g.arrange(P1, &[id::ESTATE, id::ESTATE], &[id::SILVER; 12], &[], &[]);
    g.set_favors(P1, 2);
    g.play(id::POSSESSION);
    g.next_turn();
    keep(&mut g, &[id::ESTATE, id::ESTATE]);
    assert_eq!((g.turn().1, [id::SILVER, id::ESTATE].map(|c| known(&g, c))), (TurnKind::Normal, [5, 2]));
}

/// The Clean-up of an Outpost turn keeps cards as any other does.
#[test]
fn coastal_haven_at_the_end_of_an_outpost_turn() {
    let mut g = ready(HAVEN, &["Outpost"], 1, &[id::OUTPOST], &[&[id::GOLD][..], &[id::COPPER; 11]].concat());
    g.play(id::OUTPOST);
    while g.turn().1 == TurnKind::Normal {
        g.step(Choice::Stop);
    }
    assert_eq!((g.turn().1, g.size(Loc::Hand(P0)), g.favors()[0]), (TurnKind::Outpost, 3, 1));
    keep(&mut g, &[id::GOLD]);
    assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), hand_of(&g, P0, id::GOLD)), (P1, 6, 1));
}

/// The step that keeps a card and ends the turn logs the same for the other player whichever card
/// it is.
#[test]
fn coastal_haven_logs_the_end_of_the_turn_without_the_kept_card() {
    let build = |x, y| ready(HAVEN, &[], 1, &[x, id::ESTATE], &[y, id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
    let [a, b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
        let mut g = build(x, y);
        while !has(&g, HAVEN) {
            g.step(Choice::Stop);
        }
        g.step(card(HAVEN));
        g.log_of_choice(card(x), P1)
    });
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

/// Chains of plays and replays, each replay inside the last or in random orders, with every Royal
/// Carriage on the mat, stay within the bound of the stack.
#[test]
fn chains_of_replays_stay_within_the_bound_with_an_ally() {
    let mut rng = crate::chance::Rng::new(170);
    for ally in [CIRCLE, CAVE] {
        for others in [
            &["Throne Room"][..],
            &["Throne Room", "King's Court"],
            &["Throne Room", "King's Court", "Overlord", "Band of Misfits"],
            &["Throne Room", "Overlord", "Band of Misfits", "Watchtower", "Vassal"],
        ] {
            let piles = [&["Royal Carriage", "Underling"], others].concat();
            let k = Kingdom::from_names(&piles, &[ally.name()]).expect("a kingdom");
            let bound = k.stack_bound();
            let players: Vec<CardId> = others.iter().filter_map(|n| CardId::by_name(n)).collect();
            let mut worst = 0;
            for round in 0..400 {
                let mut g = Game::of(k.clone(), Rules::default(), 17);
                g.set_favors(P0, 60);
                g.arrange(P1, &[id::COPPER; 3], &[id::COPPER; 3], &[], &[]);
                if others.contains(&"Watchtower") {
                    g.to_hand(P1, id::WATCHTOWER);
                }
                for _ in 0..10 {
                    g.to_mat(P0, id::ROYAL_CARRIAGE);
                }
                let mut hand = vec![id::UNDERLING; 4];
                for &c in players.iter().filter(|&&c| c != id::WATCHTOWER && c != id::VASSAL) {
                    let n = 10u8.min(g.count(Loc::Supply, c));
                    hand.extend(vec![c; n as usize]);
                }
                g.arrange(P0, &hand, &[], &[id::COPPER; 6], &[]);
                if g.asks().map(|a| a.1) == Some(Asker::Turn(Phase::Start)) {
                    g.step(Choice::Stop);
                }
                g.action_phase();
                g.max = Default::default();
                let turn = g.turn().2;
                let mut replayed = false;
                for _ in 0..600 {
                    if g.turn().2 != turn || g.past_actions() {
                        break;
                    }
                    let mut legal = g.legal();
                    let stop = legal.contains(&Choice::Stop);
                    if legal.len() > 1 && rng.below(12) != 0 {
                        legal.retain(|&c| c != Choice::Stop);
                    }
                    let carriage = card(id::ROYAL_CARRIAGE);
                    let next = [id::THRONE_ROOM, id::KINGS_COURT, LIAISON, CIRCLE, id::WATCHTOWER].map(card);
                    let next = next.into_iter().find(|c| replayed && legal.contains(c));
                    let straight = round < 100 && rng.below(60) != 0;
                    let c = if let Some(c) = next.filter(|_| straight) {
                        c
                    } else if legal.contains(&carriage) && (straight || rng.below(4) != 0) {
                        carriage
                    } else if straight && stop && !matches!(g.asks(), Some((_, Asker::Turn(_), 0))) {
                        Choice::Stop
                    } else {
                        legal[rng.below(legal.len() as u32) as usize]
                    };
                    replayed = c == carriage || replayed && c == card(CIRCLE);
                    g.step(c);
                }
                worst = worst.max(g.max.stack);
            }
            println!("{} with {others:?}: stack {worst} of {bound}", ally.name());
            assert!(worst <= bound, "{} with {others:?}: {worst} of {bound}", ally.name());
        }
    }
}

/// The Inn's shuffle and the Ally want the Inn: shuffled in, it is out of reach; left out of the
/// shuffle, it can still go on top.
#[test]
fn trappers_lodge_beside_an_inn() {
    let mut g = ready(LODGE, &["Inn", "Village"], 1, &[], &[id::COPPER; 5]);
    g.arrange(P0, &[], &[id::COPPER; 5], &[], &[id::VILLAGE]);
    g.add_coins(5);
    g.action_phase();
    g.until(P0, Phase::Buy);
    g.step(card(id::INN));
    assert!(has(&g, id::INN) && has(&g, LODGE), "{:?} {:?}", g.asks(), g.legal());
    for takes_itself in [true, false] {
        let mut h = g;
        h.step(card(id::INN));
        let c = card(if takes_itself { id::INN } else { id::VILLAGE });
        h.step(c);
        h.close(id::INN);
        assert_eq!(has(&h, LODGE), !takes_itself, "{:?} {:?}", h.asks(), h.legal());
    }
    g.step(card(LODGE));
    assert_eq!(g.count(Loc::Deck(P0), id::INN), 1);
}

/// The deepest stack of a use at the start of a turn whose discard gives a card that others hear.
#[test]
fn cave_dwellers_keeps_its_bound_under_a_tunnel() {
    let k = Kingdom::from_names(&["Underling", "Tunnel", "Watchtower"], &["Cave Dwellers"]).expect("a kingdom");
    let bound = k.stack_bound();
    let mut g = Game::of(k, Rules::default(), 17);
    g.arrange(P0, &[id::TUNNEL, id::WATCHTOWER], &[], &[], &[id::ESTATE]);
    g.max = Default::default();
    g.step(card(CAVE));
    g.step(card(id::TUNNEL));
    g.step(card(id::TUNNEL));
    while has(&g, id::WATCHTOWER) {
        g.step(card(id::WATCHTOWER));
        let c = g.legal()[0];
        g.step(c);
    }
    assert!(g.max.stack <= bound);
}

/// The other player reads the same log whichever card is kept.
#[test]
fn coastal_haven_logs_no_kept_card() {
    let mut g = ready(HAVEN, &[], 2, &[id::GOLD, id::SILVER, id::ESTATE], &[id::COPPER; 6]);
    while !has(&g, HAVEN) {
        g.step(Choice::Stop);
    }
    g.step(card(HAVEN));
    let [a, b] = [id::GOLD, id::SILVER].map(|c| format!("{:?}", g.log_of_choice(card(c), P1)));
    assert_eq!(a, b);
}

/// Underling by every host its cost allows: a card, an Action and a Favor for each play.
#[test]
fn underling_by_every_host() {
    for &host in Host::of(LIAISON) {
        let mut g = hosted_after(&[], host, LIAISON, &[id::ESTATE], &[], |g| g.set_favors(P0, 0));
        host.again(&mut g);
        let n = host.plays();
        assert_eq!(g.favors(), [n, 1], "{host:?}");
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1 + n, n as u8), "{host:?}");
    }
}

/// Setup: one Ally with a Liaison, wherever the Liaison is, and none without.
#[test]
fn setup_of_the_allies() {
    let why = |piles: &[&str], cards: &[&str]| {
        let k = Kingdom::from_names(piles, cards);
        k.and_then(|k| k.start(Rules::default(), &mut crate::chance::Rng::new(1)).map(|s| s.tokens.map(|t| t.favors)))
    };
    for ally in [CAVE, CIRCLE, HAVEN, LODGE] {
        assert_eq!(why(&["Underling"], &[ally.name()]), Ok([1, 1]));
        assert!(matches!(why(&["Village"], &[ally.name()]), Err(SetupError::Ally { .. })));
    }
    assert!(matches!(why(&["Underling"], &[]), Err(SetupError::Ally { .. })));
    assert!(matches!(why(&["Underling"], &["Cave Dwellers", "Coastal Haven"]), Err(SetupError::Ally { .. })));
    let mouse = |cards: &[&str], m: &str| {
        let k = Kingdom::from_names(&["Village"], cards).and_then(|k| k.with_mouse(m));
        k.and_then(|k| k.start(Rules::default(), &mut crate::chance::Rng::new(1)).map(|_| ()))
    };
    assert!(matches!(mouse(&["Way of the Mouse"], "Underling"), Err(SetupError::Ally { .. })));
    assert!(matches!(mouse(&["Way of the Mouse", "Cave Dwellers"], "Moat"), Err(SetupError::Ally { .. })));
    assert_eq!(mouse(&["Way of the Mouse", "Cave Dwellers"], "Underling"), Ok(()));
    let start = Kingdom::from_names(&["Village"], &[])
        .expect("a kingdom")
        .start(Rules::default(), &mut crate::chance::Rng::new(1));
    assert_eq!(start.expect("a game").tokens.map(|t| t.favors), [0, 0]);
}
