//! Scenes written from `docs/rules/` alone for the cards of `trash_b.rs`, beside the tests of the
//! card files.

use super::kit::*;
use super::tests::scene;
use crate::setup::Kingdom;

const FIRST: Choice = Choice::Mode(0);
const SECOND: Choice = Choice::Mode(1);
const COPPERS: [CardId; 12] = [id::COPPER; 12];

fn game(piles: &[&str], landscapes: &[&str]) -> Game {
    Game::of(Kingdom::from_names(piles, landscapes).expect("cards the loop runs"), Rules::default(), 17)
}

/// P0 holds `hand` over Coppers at its Action decision, with one of each of `trash` in the trash.
fn ready(piles: &[&str], hand: &[CardId], trash: &[CardId]) -> Game {
    let mut g = game(piles, &[]);
    g.arrange(P0, hand, &COPPERS, &[], &[]);
    for &c in trash {
        g.drain(c, 1);
    }
    g.action_phase();
    g
}

/// The question of `by`, which must be `p`'s.
fn asked(g: &Game, p: Player, by: CardId) {
    assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((p, Asker::Card(by))), "{:?}", g.legal());
}

fn names(g: &Game) -> Vec<&'static str> {
    let mut n: Vec<_> = offered(&g.legal()).into_iter().flatten().collect();
    n.sort_unstable();
    n
}

fn window(g: &Game) -> bool {
    g.asks().is_some_and(|a| matches!(a.1, Asker::Turn(_)) && a.2 == 1)
}

// ---- Graverobber

const ROBBED: [CardId; 9] =
    [id::SILVER, id::ESTATE, id::GOLD, id::PROVINCE, id::DUCHY, id::FAMILIAR, id::ENGINEER, id::EXPAND, id::VILLAGE];
const ROBBERS: [&str; 7] = ["Graverobber", "Highway", "Familiar", "Engineer", "Expand", "Village", "Moat"];

#[test]
fn graverobber_takes_three_to_six_as_the_costs_stand_onto_the_deck() {
    let mut g = ready(&ROBBERS, &[id::GRAVEROBBER], &ROBBED);
    let mut cheap = g;
    cheap.to_hand(P0, id::HIGHWAY);
    cheap.play(id::HIGHWAY);
    g.play(id::GRAVEROBBER);
    asked(&g, P0, id::GRAVEROBBER);
    let supply = g.count(Loc::Supply, id::GOLD);
    g.step(FIRST);
    assert_eq!(names(&g), ["Duchy", "Gold", "Silver", "Village"]);
    assert!(!g.legal().contains(&Choice::Stop));
    g.step(card(id::GOLD));
    assert_eq!((g.count(Loc::Deck(P0), id::GOLD), g.count(Loc::Trash, id::GOLD)), (1, 0));
    assert_eq!((g.seen(P1, Loc::Deck(P0), id::GOLD), g.count(Loc::Supply, id::GOLD)), (1, supply));
    assert!(g.past_actions());

    cheap.play(id::GRAVEROBBER);
    cheap.step(FIRST);
    assert_eq!(names(&cheap), ["Duchy", "Expand", "Gold"]);
}

#[test]
fn graverobber_s_halves_with_nothing_to_do_may_be_chosen() {
    for half in [FIRST, SECOND] {
        let mut g = ready(&ROBBERS, &[id::GRAVEROBBER, id::GOLD], &[id::PROVINCE, id::FAMILIAR]);
        let trash = g.size(Loc::Trash);
        g.play(id::GRAVEROBBER);
        g.step(half);
        assert!(g.past_actions(), "{half:?} {:?}", g.asks());
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Discard(P0)), g.size(Loc::Hand(P0))), (trash, 0, 1));
    }
}

#[test]
fn graverobber_reads_the_trashed_card_s_cost_with_its_potion_and_debt() {
    for (c, want) in [
        (id::FAMILIAR, vec!["Copper", "Curse", "Duchy", "Estate", "Expand"]),
        (id::ENGINEER, vec!["Copper", "Curse", "Engineer", "Estate", "Moat", "Silver", "Village"]),
        (
            id::MOAT,
            vec!["Copper", "Curse", "Duchy", "Estate", "Graverobber", "Highway", "Moat", "Potion", "Silver", "Village"],
        ),
    ] {
        let mut g = ready(&ROBBERS, &[id::GRAVEROBBER, c, id::COPPER], &[]);
        g.play(id::GRAVEROBBER);
        g.step(SECOND);
        if g.legal() == [card(c)] {
            g.step(card(c));
        }
        asked(&g, P0, id::GRAVEROBBER);
        assert!(!g.legal().contains(&Choice::Stop));
        if c == id::FAMILIAR {
            for (x, ok) in [(id::FAMILIAR, true), (id::GOLD, true), (id::POTION, true), (id::EXPAND, false)] {
                assert_eq!(g.legal().contains(&card(x)), ok, "{}", x.name());
            }
            continue;
        }
        assert_eq!(names(&g), want, "{}", c.name());
    }
}

/// Three Highways: a Moat costs 0 and a Gold 3.
#[test]
fn graverobber_s_limit_is_read_when_the_card_is_gained() {
    let hand = [id::GRAVEROBBER, id::MOAT, id::HIGHWAY, id::HIGHWAY, id::HIGHWAY];
    let mut g = ready(&ROBBERS, &hand, &[]);
    for _ in 0..3 {
        g.play(id::HIGHWAY);
    }
    g.play(id::GRAVEROBBER);
    g.step(SECOND);
    assert!(g.legal().contains(&card(id::GOLD)));
    assert!(!g.legal().contains(&card(id::EXPAND)));
}

#[test]
fn graverobber_twice_under_throne_room_and_rats_draw_before_the_gain() {
    let mut g =
        ready(&["Graverobber", "Throne Room", "Rats"], &[id::THRONE_ROOM, id::GRAVEROBBER, id::RATS, id::GOLD], &[]);
    g.play(id::THRONE_ROOM);
    if g.asks().map(|a| a.1) == Some(Asker::Card(id::THRONE_ROOM)) {
        g.step(card(id::GRAVEROBBER));
    }
    g.step(SECOND);
    asked(&g, P0, id::GRAVEROBBER);
    assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::COPPER)), (2, 1), "Rats drew first");
    g.step(card(id::GOLD));
    assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
    g.step(FIRST);
    if g.legal() == [card(id::RATS)] {
        g.step(card(id::RATS));
    }
    assert_eq!((g.count(Loc::Deck(P0), id::RATS), g.count(Loc::Trash, id::RATS)), (1, 0));
}

/// The possessor gains at the card's usual place, and the possessed player's trashed Action is
/// set aside, out of reach of a second play.
#[test]
fn graverobber_in_a_possessed_turn() {
    let piles = ["Graverobber", "Throne Room", "Market"];
    let mut g = possessed(&piles, &[id::THRONE_ROOM, id::GRAVEROBBER, id::MARKET, id::ESTATE], &COPPERS);
    g.play(id::THRONE_ROOM);
    if g.asks().map(|a| a.1) == Some(Asker::Card(id::THRONE_ROOM)) {
        g.step(card(id::GRAVEROBBER));
    }
    assert_eq!(g.actor(), Some(P0));
    let mut from_trash = g;
    g.step(SECOND);
    g.step(card(id::GOLD));
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::PossessedTrash(P1), id::MARKET)), (1, 1));
    g.step(FIRST);
    assert!(g.past_actions(), "nothing of the kind in the trash: {:?}", g.asks());
    assert_eq!(g.count(Loc::PossessedTrash(P1), id::MARKET), 1);

    from_trash.drain(id::GOLD, 1);
    from_trash.step(FIRST);
    assert_eq!((from_trash.count(Loc::Discard(P0), id::GOLD), from_trash.size(Loc::Deck(P1))), (1, 12));
}

/// A gain from the trash opens the gain window: Watchtower sends the card back, a Skulk brings its
/// Gold, a Border Village a cheaper card from the Supply.
#[test]
fn what_is_gained_from_the_trash_is_gained() {
    let piles = ["Graverobber", "Watchtower", "Skulk", "Border Village"];
    let mut g = ready(&piles, &[id::GRAVEROBBER, id::WATCHTOWER], &[id::GOLD]);
    g.play(id::GRAVEROBBER);
    g.step(FIRST);
    assert!(window(&g), "{:?}", g.asks());
    g.step(card(id::WATCHTOWER));
    g.step(FIRST);
    assert_eq!((g.count(Loc::Trash, id::GOLD), g.size(Loc::Deck(P0))), (1, 12));

    let mut g = ready(&piles, &[id::GRAVEROBBER], &[id::SKULK]);
    g.play(id::GRAVEROBBER);
    g.step(FIRST);
    assert_eq!((g.count(Loc::Deck(P0), id::SKULK), g.count(Loc::Discard(P0), id::GOLD)), (1, 1));

    let mut g = ready(&piles, &[id::GRAVEROBBER], &[id::BORDER_VILLAGE]);
    let supply = g.count(Loc::Supply, id::BORDER_VILLAGE);
    g.play(id::GRAVEROBBER);
    g.step(FIRST);
    asked(&g, P0, id::BORDER_VILLAGE);
    g.step(card(id::GRAVEROBBER));
    assert_eq!((g.count(Loc::Deck(P0), id::BORDER_VILLAGE), g.count(Loc::Discard(P0), id::GRAVEROBBER)), (1, 1));
    assert_eq!(g.count(Loc::Supply, id::BORDER_VILLAGE), supply);
}

// ---- Rogue

const ROGUES: [&str; 7] = ["Rogue", "Moat", "Highway", "Familiar", "Rats", "Feodum", "Throne Room"];

#[test]
fn rogue_gains_when_the_trash_has_one_and_moat_does_not_stop_it() {
    let mut g = ready(&ROGUES, &[id::ROGUE], &[id::GOLD, id::SILVER, id::MOAT, id::PROVINCE]);
    g.arrange(P1, &[id::MOAT], &[id::SILVER, id::SILVER], &[], &[]);
    g.play(id::ROGUE);
    assert_eq!(g.asks().map(|a| a.0), Some(P1), "an Attack: the Moat may be shown");
    g.step(card(id::MOAT));
    if window(&g) {
        g.step(Choice::Stop);
    }
    asked(&g, P0, id::ROGUE);
    assert_eq!((names(&g), g.coins()), (vec!["Gold", "Silver"], 2));
    assert!(!g.legal().contains(&Choice::Stop));
    g.step(card(id::GOLD));
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Deck(P1))), (1, 2));
}

/// P0's Rogue meets `top` over P1's deck and `discard`, with nothing to gain in the trash.
fn attacked(piles: &[&str], top: &[CardId], discard: &[CardId]) -> Game {
    let mut g = ready(piles, &[id::ROGUE], &[]);
    g.arrange(P1, &[id::COPPER], top, &[], discard);
    g.play(id::ROGUE);
    g
}

#[test]
fn rogue_s_attack_trashes_one_of_two_as_the_attacked_player_chooses() {
    let mut g = attacked(&ROGUES, &[id::GOLD, id::SILVER, id::COPPER], &[]);
    asked(&g, P1, id::ROGUE);
    assert_eq!((g.actor(), names(&g)), (Some(P1), vec!["Gold", "Silver"]));
    assert!(!g.legal().contains(&Choice::Stop));
    g.step(card(id::SILVER));
    assert_eq!((g.count(Loc::Trash, id::SILVER), g.count(Loc::Discard(P1), id::GOLD)), (1, 1));
    assert_eq!((g.size(Loc::Discard(P1)), g.size(Loc::Deck(P1)), g.coins()), (1, 1, 2));

    let g = attacked(&ROGUES, &[id::FAMILIAR, id::PROVINCE, id::COPPER], &[]);
    assert_eq!((g.count(Loc::Trash, id::FAMILIAR), g.size(Loc::Discard(P1))), (0, 2));

    let g = attacked(&ROGUES, &[id::COPPER, id::GOLD, id::COPPER], &[]);
    assert_eq!((g.count(Loc::Trash, id::GOLD), g.top_of_discard(P1)), (1, Some(id::COPPER)));

    let g = attacked(&ROGUES, &[id::ESTATE], &[id::GOLD]);
    assert_eq!((g.count(Loc::Trash, id::GOLD), g.count(Loc::Discard(P1), id::ESTATE)), (1, 1), "a reshuffle");
    let g = attacked(&ROGUES, &[], &[]);
    assert!(g.past_actions());
}

#[test]
fn rogue_reads_the_costs_with_a_highway() {
    let mut g = ready(&ROGUES, &[id::ROGUE, id::HIGHWAY], &[id::SILVER]);
    g.play(id::HIGHWAY);
    g.arrange(P1, &[], &[id::SILVER, id::RATS, id::COPPER], &[], &[]);
    g.play(id::ROGUE);
    // The Silver in the trash costs 2 now, so it attacks; of the two only the Rats cost 3.
    assert_eq!(g.count(Loc::Trash, id::RATS), 1);
    assert_eq!((g.count(Loc::Hand(P1), id::COPPER), g.count(Loc::Discard(P1), id::SILVER)), (1, 1));
}

/// The trash comes first with its effect, then the other card is discarded; the Rats draw the card
/// under the two.
#[test]
fn rogue_s_victim_gains_its_silvers_before_the_other_card_is_discarded() {
    let g = attacked(&ROGUES, &[id::FEODUM, id::ESTATE, id::GOLD], &[]);
    assert_eq!((g.count(Loc::Discard(P1), id::SILVER), g.count(Loc::Discard(P0), id::SILVER)), (3, 0));
    assert_eq!(g.top_of_discard(P1), Some(id::ESTATE));
    let g = attacked(&ROGUES, &[id::RATS, id::ESTATE, id::GOLD], &[]);
    assert_eq!((g.count(Loc::Hand(P1), id::GOLD), g.count(Loc::Discard(P1), id::ESTATE)), (1, 1));
}

#[test]
fn rogue_twice_takes_what_the_first_play_trashed_or_attacks_after_a_gain() {
    let throne = |trash: &[CardId]| {
        let mut g = ready(&ROGUES, &[id::THRONE_ROOM, id::ROGUE], trash);
        g.arrange(P1, &[], &[id::GOLD, id::COPPER, id::SILVER, id::ESTATE, id::COPPER], &[], &[]);
        g.play(id::THRONE_ROOM);
        if g.asks().map(|a| a.1) == Some(Asker::Card(id::THRONE_ROOM)) {
            g.step(card(id::ROGUE));
        }
        assert!(g.past_actions(), "{:?}", g.asks());
        g
    };
    let g = throne(&[]);
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Deck(P1)), g.coins()), (1, 3, 4));
    let g = throne(&[id::FEODUM]);
    assert_eq!((g.count(Loc::Discard(P0), id::FEODUM), g.count(Loc::Trash, id::GOLD)), (1, 1));
}

#[test]
fn rogue_in_a_possessed_turn() {
    let mut g = possessed(&["Rogue"], &[id::ROGUE], &[id::SILVER, id::SILVER]);
    g.arrange(P0, &[], &[id::GOLD, id::SILVER, id::COPPER], &[], &[]);
    let mut gains = g;
    g.play(id::ROGUE);
    asked(&g, P0, id::ROGUE);
    assert_eq!(g.actor(), Some(P0));
    g.step(card(id::SILVER));
    assert_eq!((g.count(Loc::Trash, id::SILVER), g.count(Loc::Discard(P0), id::GOLD), g.coins()), (1, 1, 2));
    gains.drain(id::GOLD, 1);
    gains.play(id::ROGUE);
    assert_eq!((gains.count(Loc::Discard(P0), id::GOLD), gains.size(Loc::Discard(P1))), (1, 0));
}

/// Both players see the two cards: the worlds differ in the card under them.
#[test]
fn rogue_shows_two_cards_and_not_the_third() {
    let w = worlds(&ROGUES, id::GOLD, id::PROVINCE, |g, x, y| {
        g.arrange(P0, &[id::ROGUE], &COPPERS, &[], &[]);
        g.arrange(P1, &[y, id::COPPER], &[id::SILVER, id::DUCHY, x, id::COPPER], &[], &[]);
        g.action_phase();
    });
    let picks = [card(id::ROGUE), card(id::DUCHY)];
    unseen(P0, w, &picks);
    let g = attacked(&ROGUES, &[id::GOLD, id::SILVER, id::COPPER], &[]);
    let seen = |c| g.seen(P0, Loc::Aside(P1), c);
    assert_eq!([id::GOLD, id::SILVER].map(seen), [1, 1], "revealed");
}

#[test]
fn a_horse_in_the_trash_is_gained_from_there() {
    for by in ["Rogue", "Graverobber", "Lurker"] {
        let me = match by {
            "Rogue" => id::ROGUE,
            "Graverobber" => id::GRAVEROBBER,
            _ => id::LURKER,
        };
        let mut g = ready(&[by, "Paddock"], &[me], &[]);
        let k = g.slot(id::HORSE);
        let kinds = g.s.kinds;
        g.to_hand(P1, id::HORSE);
        g.s.zones.apply(&kinds, P1, P1, crate::zones::Move::Trash(k, Loc::Hand(P1)), &mut g.rng);
        let pile = g.count(Loc::Supply, id::HORSE);
        assert_eq!(g.count(Loc::Trash, id::HORSE), 1);
        g.play(me);
        if by != "Rogue" {
            g.step(if by == "Lurker" { SECOND } else { FIRST });
        }
        assert_eq!((g.count(Loc::Trash, id::HORSE), g.count(Loc::Supply, id::HORSE)), (0, pile), "{by}");
        let at = if by == "Graverobber" { Loc::Deck(P0) } else { Loc::Discard(P0) };
        assert_eq!(g.count(at, id::HORSE), 1, "{by}");
    }
}

// ---- Maelstrom, Raid

/// P0 at its Buy decision with twenty coins, five Buys and `hand`; P1 holds `theirs`.
fn buying(piles: &[&str], landscapes: &[&str], played: &[CardId], hand: &[CardId], theirs: &[CardId]) -> Game {
    let mut g = game(piles, landscapes);
    g.buy_phase(P0, played);
    for &c in hand {
        g.to_hand(P0, c);
    }
    g.add_coins(20);
    g.set_buys(5);
    g.arrange(P1, theirs, &COPPERS, &[], &[]);
    g
}

const FIVE: [CardId; 5] = [id::GOLD, id::SILVER, id::COPPER, id::ESTATE, id::DUCHY];

fn trash_all(g: &mut Game, by: CardId, p: Player) -> usize {
    let mut n = 0;
    while g.asks().map(|a| (a.0, a.1)) == Some((p, Asker::Card(by))) {
        let c = g.legal()[0];
        g.step(c);
        n += 1;
    }
    n
}

#[test]
fn maelstrom_trashes_three_or_all_and_five_cards_lose_one() {
    for (mine, theirs, lost) in [(4, 5, 1), (3, 4, 0), (2, 5, 1), (0, 6, 1)] {
        let hand = &[id::COPPER, id::ESTATE, id::SILVER, id::GOLD][..mine];
        let theirs = &[&FIVE[..], &[id::MOAT]].concat()[..theirs];
        let mut g = buying(&["Moat"], &["Maelstrom"], &[id::COPPER], hand, theirs);
        let (coins, trash) = (g.coins(), g.size(Loc::Trash));
        g.step(card(id::MAELSTROM));
        assert_eq!(g.coins(), coins - 4);
        trash_all(&mut g, id::MAELSTROM, P0);
        assert_eq!(usize::from(g.size(Loc::Hand(P0))), mine.saturating_sub(3), "{mine}");
        if lost == 1 {
            asked(&g, P1, id::MAELSTROM);
            assert_eq!((g.actor(), g.legal().contains(&Choice::Stop)), (Some(P1), false));
            assert!(g.legal().len() >= 5);
            g.step(card(id::ESTATE));
        }
        assert_eq!(usize::from(g.size(Loc::Hand(P1))), theirs.len() - lost);
        assert_eq!(usize::from(g.size(Loc::Trash) - trash), mine.min(3) + lost);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
    }
}

/// Three Feodums at once: nine Silvers for the buyer; P1's own three go to P1.
#[test]
fn maelstrom_on_feodums_gives_each_its_owner_s_silvers() {
    let theirs = [id::FEODUM, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
    let mut g = buying(&["Feodum"], &["Maelstrom"], &[id::COPPER], &[id::FEODUM; 3], &theirs);
    g.step(card(id::MAELSTROM));
    trash_all(&mut g, id::MAELSTROM, P0);
    while window(&g) {
        let c = g.legal()[0];
        g.step(c);
    }
    g.step(card(id::FEODUM));
    assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::SILVER)), [9, 3]);
}

#[test]
fn maelstrom_and_raid_in_a_possessed_turn() {
    let k = Kingdom::from_names(&["Possession", "Silver Mine"], &["Maelstrom", "Raid"]).expect("a kingdom");
    let mut g = Game::of(k, Rules::default(), 17);
    g.arrange(P0, &[id::POSSESSION], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::POSSESSION);
    g.arrange(P1, &[id::SILVER, id::SILVER], &COPPERS, &[], &[]);
    g.next_turn();
    assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
    g.arrange(P0, &FIVE, &COPPERS, &[], &[]);
    g.until(P1, Phase::Treasure);
    g.step(FIRST);
    g.until(P1, Phase::Buy);
    for c in [id::COPPER, id::ESTATE, id::ESTATE] {
        g.to_hand(P1, c);
    }
    g.add_coins(20);
    g.set_buys(3);
    let trash = g.size(Loc::Trash);
    g.step(card(id::MAELSTROM));
    assert_eq!(trash_all(&mut g, id::MAELSTROM, P1) + usize::from(g.size(Loc::Hand(P1))), 0);
    assert_eq!((g.size(Loc::PossessedTrash(P1)), g.size(Loc::Trash)), (3, trash));
    asked(&g, P0, id::MAELSTROM);
    g.step(card(id::GOLD));
    assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Trash)), (4, trash + 1));
    g.step(card(id::RAID));
    assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::SILVER)), [2, 0]);
    assert!(g.tokens(P0).2 != 0 && g.tokens(P1).2 == 0, "the token goes to the other player");
}

#[test]
fn maelstrom_s_second_player_shows_only_what_it_trashes() {
    let make = |x, y| {
        let k = Kingdom::from_names(&["Moat"], &["Maelstrom"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.buy_phase(P0, &[id::COPPER]);
        g.add_coins(9);
        g.set_buys(2);
        g.arrange(P1, &[x, id::SILVER, id::COPPER, id::ESTATE, id::DUCHY], &[y, id::COPPER], &[], &[]);
        g
    };
    unseen(P0, [make(id::GOLD, id::PROVINCE), make(id::PROVINCE, id::GOLD)], &[card(id::MAELSTROM), card(id::DUCHY)]);
}

#[test]
fn raid_counts_silvers_in_play_and_leaves_a_token() {
    let played = [id::SILVER, id::SILVER, id::GOLD];
    let mut g = buying(&["Watchtower"], &["Raid"], &played, &[id::SILVER], &FIVE);
    let coins = g.coins();
    g.step(card(id::RAID));
    assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.coins()), (2, coins - 5));
    assert!(g.tokens(P1).2 != 0 && g.tokens(P0).2 == 0);
    g.step(card(id::RAID));
    assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 4);
    g.next_turn();
    assert_eq!(g.size(Loc::Hand(P1)), 5);
    g.next_turn();
    assert_eq!((g.size(Loc::Hand(P1)), g.tokens(P1).2), (4, 0));

    let mut g = buying(&["Watchtower"], &["Raid"], &played, &[id::WATCHTOWER], &FIVE);
    g.drain(id::SILVER, g.count(Loc::Supply, id::SILVER) - 1);
    g.step(card(id::RAID));
    g.step(card(id::WATCHTOWER));
    g.step(SECOND);
    assert_eq!((g.count(Loc::Deck(P0), id::SILVER), g.count(Loc::Discard(P0), id::SILVER)), (1, 0));
    assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));

    let mut g = buying(&["King's Cache"], &["Raid"], &[id::GOLD], &[], &FIVE);
    g.step(card(id::RAID));
    assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 0);
    assert!(g.tokens(P1).2 != 0);
}

// ---- Feodum

#[test]
fn feodum_counts_silvers_everywhere_and_gives_three_when_trashed() {
    let mut g = ready(&["Feodum", "Chapel"], &[id::CHAPEL, id::FEODUM, id::FEODUM, id::SILVER, id::SILVER], &[]);
    assert_eq!((g.vp()[0], g.count(Loc::Supply, id::FEODUM)), (0, 6));
    g.arrange(
        P0,
        &[id::CHAPEL, id::FEODUM, id::FEODUM, id::SILVER, id::SILVER],
        &[id::SILVER; 3],
        &[],
        &[id::SILVER; 2],
    );
    g.action_phase();
    assert_eq!(g.vp()[0], 4, "seven Silvers");
    g.drain(id::SILVER, g.count(Loc::Supply, id::SILVER) - 2);
    g.play(id::CHAPEL);
    g.step(card(id::FEODUM));
    g.step(Choice::Stop);
    assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Supply, id::SILVER)), (4, 0));
    assert_eq!(g.vp()[0], 3, "nine Silvers, one Feodum");
}

#[test]
fn feodum_trashed_from_the_supply_gives_its_silvers_to_the_one_who_trashes() {
    let mut g = buying(&["Feodum"], &["Salt the Earth"], &[id::COPPER], &[], &[]);
    g.step(card(id::SALT_THE_EARTH));
    g.step(card(id::FEODUM));
    assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::SILVER)), [3, 0]);
}

#[test]
fn feodum_in_a_possessed_turn_brings_the_possessor_its_silvers() {
    let mut g = possessed(&["Feodum", "Chapel"], &[id::CHAPEL, id::FEODUM], &COPPERS);
    g.play(id::CHAPEL);
    g.step(card(id::FEODUM));
    g.close(id::CHAPEL);
    assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::SILVER)), [3, 0]);
    assert_eq!(g.count(Loc::PossessedTrash(P1), id::FEODUM), 1);
}

// ---- Mint

#[test]
fn mint_copies_a_treasure_of_the_hand_from_the_supply() {
    let piles = ["Mint", "Pooka", "Humble Castle", "Familiar"];
    let hand = [id::MINT, id::GOLD, id::POTION, id::CURSED_GOLD, id::HUMBLE_CASTLE, id::ESTATE];
    let mut g = game(&piles, &[]);
    g.arrange(P0, &hand, &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::MINT);
    asked(&g, P0, id::MINT);
    assert!(g.legal().contains(&Choice::Stop));
    assert_eq!(names(&g), ["Cursed Gold", "Gold", "Humble Castle", "Potion"]);
    for (c, n) in [(id::GOLD, 1), (id::POTION, 1), (id::CURSED_GOLD, 0), (id::HUMBLE_CASTLE, 0)] {
        let mut g = g;
        g.step(card(c));
        assert_eq!((g.count(Loc::Discard(P0), c), g.size(Loc::Discard(P0))), (n, n.into()), "{}", c.name());
        assert_eq!((g.count(Loc::Hand(P0), c), g.seen(P1, Loc::Hand(P0), c)), (1, 1), "{}", c.name());
        assert!(g.past_actions());
    }
    let mut none = g;
    none.step(Choice::Stop);
    assert_eq!((none.size(Loc::Discard(P0)), none.seen(P1, Loc::Hand(P0), id::GOLD)), (0, 0));
    g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD));
    g.step(card(id::GOLD));
    assert_eq!((g.size(Loc::Discard(P0)), g.seen(P1, Loc::Hand(P0), id::GOLD)), (0, 1));
}

#[test]
fn mint_in_a_possessed_turn_copies_for_the_possessor() {
    let mut g = possessed(&["Mint"], &[id::MINT, id::GOLD], &COPPERS);
    g.play(id::MINT);
    g.step(card(id::GOLD));
    assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD)), [1, 0]);
}

#[test]
fn mint_gained_trashes_the_treasures_in_play_but_no_duration() {
    let played = [id::SILVER, id::GOLD, id::ASTROLABE, id::HUMBLE_CASTLE];
    let mut g = buying(&["Mint", "Astrolabe", "Humble Castle"], &[], &played, &[id::GOLD], &[]);
    let (coins, trash) = (g.coins(), g.size(Loc::Trash));
    g.step(card(id::MINT));
    assert_eq!((g.coins(), g.size(Loc::Trash)), (coins - 5, trash + 3));
    assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::InPlay(P0), id::ASTROLABE)), (1, 1));
    assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Discard(P0), id::MINT)), (1, 1));
}

/// Watchtower may take the Mint away first or after: the Treasures go all the same.
#[test]
fn mint_and_watchtower_in_either_order() {
    for first in [id::WATCHTOWER, id::MINT] {
        let mut g = buying(&["Mint", "Watchtower"], &[], &[id::SILVER], &[id::WATCHTOWER], &[]);
        g.step(card(id::MINT));
        assert!(window(&g));
        assert_eq!(names(&g), ["Mint", "Watchtower"]);
        g.step(card(first));
        if first == id::WATCHTOWER {
            g.step(FIRST);
        }
        while window(&g) {
            let c = g.legal().into_iter().find(|&c| c != Choice::Stop).expect("a card");
            g.step(c);
        }
        if g.asks().map(|a| a.1) == Some(Asker::Card(id::WATCHTOWER)) {
            g.step(FIRST);
        }
        assert_eq!((g.count(Loc::Trash, id::MINT), g.count(Loc::InPlay(P0), id::SILVER)), (1, 0), "{first:?}");
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
    }
}

#[test]
fn mint_bought_in_a_possessed_turn_is_the_possessor_s_and_leaves_the_treasures() {
    let mut g = possessed(&["Mint"], &[id::GOLD, id::SILVER], &COPPERS);
    g.until(P1, Phase::Treasure);
    g.step(FIRST);
    g.until(P1, Phase::Buy);
    g.set_buys(2);
    g.step(card(id::MINT));
    assert_eq!((g.count(Loc::Discard(P0), id::MINT), g.size(Loc::InPlay(P1))), (1, 2));
}

/// King's Cache stays with an Astrolabe it played three times. Trashed by the Mint, it takes the
/// two plays it added with it at the end of the turn (`docs/rules/cards/seaside.md`, a Duration out
/// of play; `docs/rules/cards/prosperity.md`, Mint). A kingdom that setup refuses has no such play.
#[test]
fn a_mint_that_trashes_king_s_cache_ends_the_plays_it_added() {
    let piles = ["Mint", "King's Cache", "Astrolabe"];
    if Kingdom::from_names(&piles, &[]).is_err() {
        return;
    }
    let mut g = game(&piles, &[]);
    g.arrange(P0, &[id::KINGS_CACHE, id::ASTROLABE], &[id::COPPER; 20], &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.play(id::KINGS_CACHE);
    if g.asks().map(|a| a.1) == Some(Asker::Card(id::KINGS_CACHE)) {
        g.step(card(id::ASTROLABE));
    }
    g.add_coins(5);
    g.until(P0, Phase::Buy);
    g.step(card(id::MINT));
    assert_eq!([id::KINGS_CACHE, id::ASTROLABE].map(|c| g.count(Loc::InPlay(P0), c)), [0, 1]);
    g.next_turn();
    g.next_turn();
    assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, 1, 2), "one play of the Astrolabe is left");
}

// ---- Cards of other units that touch these

/// Priest pays for a card its player trashes by Lurker from the Supply, by Investment and by
/// Maelstrom's set.
#[test]
fn priest_pays_for_the_trashes_of_lurker_investment_and_maelstrom() {
    let mut g = game(&["Priest", "Lurker", "Village", "Investment"], &["Maelstrom"]);
    let hand = [id::VILLAGE, id::PRIEST, id::LURKER, id::INVESTMENT, id::ESTATE, id::ESTATE, id::ESTATE];
    g.arrange(P0, &hand, &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::VILLAGE);
    g.play(id::PRIEST);
    g.step(card(id::ESTATE));
    assert_eq!(g.coins(), 2, "its own trash pays nothing");
    g.play(id::LURKER);
    g.step(FIRST);
    g.step(card(id::VILLAGE));
    assert_eq!((g.coins(), g.count(Loc::Trash, id::VILLAGE)), (4, 1));
    g.until(P0, Phase::Treasure);
    g.play(id::INVESTMENT);
    g.step(card(id::ESTATE));
    assert_eq!(g.coins(), 6);
}

/// Dame Molly trashes the other player's Feodum: its owner gains three Silvers, and Dame Molly,
/// which trashed no Knight, stays.
#[test]
fn a_knight_that_trashes_a_feodum_gives_its_owner_the_silvers() {
    let mut g = game(&["Dame Anna", "Feodum"], &[]);
    g.show_on_pile(id::DAME_MOLLY);
    g.arrange(P0, &[id::DAME_MOLLY], &COPPERS, &[], &[]);
    g.arrange(P1, &[], &[id::FEODUM, id::COPPER, id::COPPER], &[], &[]);
    g.action_phase();
    g.play(id::DAME_MOLLY);
    if g.asks().is_some_and(|a| a.1 == Asker::Card(id::DAME_MOLLY)) {
        g.step(card(id::FEODUM));
    }
    assert_eq!((g.count(Loc::Trash, id::FEODUM), g.count(Loc::Discard(P1), id::SILVER)), (1, 3));
    assert_eq!(g.count(Loc::InPlay(P0), id::DAME_MOLLY), 1);
}

/// Practice plays Lurker twice in the Buy phase: the Village the first play trashes, the second
/// gains.
#[test]
fn practice_plays_lurker_twice() {
    let mut g = game(&["Lurker", "Village"], &["Practice"]);
    g.buy_phase(P0, &[id::LURKER, id::GOLD, id::GOLD]);
    g.step(card(id::PRACTICE));
    if g.legal().contains(&card(id::LURKER)) {
        g.step(card(id::LURKER));
    }
    g.step(FIRST);
    g.step(card(id::VILLAGE));
    g.step(SECOND);
    if g.count(Loc::Trash, id::VILLAGE) == 1 {
        g.step(card(id::VILLAGE));
    }
    assert_eq!((g.count(Loc::Trash, id::VILLAGE), g.count(Loc::Discard(P0), id::VILLAGE)), (0, 1));
}

/// Procession plays Lurker twice, trashes it, and gains an Action costing one more.
#[test]
fn procession_plays_lurker_twice_and_trashes_it() {
    let mut g = game(&["Procession", "Lurker", "Village"], &[]);
    g.arrange(P0, &[id::PROCESSION, id::LURKER], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::PROCESSION);
    g.step(card(id::LURKER));
    g.step(FIRST);
    g.step(card(id::VILLAGE));
    g.step(SECOND);
    if g.count(Loc::Trash, id::VILLAGE) == 1 {
        g.step(card(id::VILLAGE));
    }
    if g.asks().is_some_and(|a| a.1 == Asker::Card(id::PROCESSION)) {
        g.step(card(id::VILLAGE));
    }
    assert_eq!((g.count(Loc::Trash, id::LURKER), g.count(Loc::Discard(P0), id::VILLAGE)), (1, 2));
}

/// Raid's token takes the one card Capital City would draw.
#[test]
fn raid_s_token_takes_capital_city_s_draw() {
    let mut g = game(&["Capital City"], &["Raid"]);
    g.arrange(P1, &[id::CAPITAL_CITY], &COPPERS, &[], &[]);
    g.buy_phase(P0, &[id::GOLD, id::SILVER, id::SILVER]);
    g.step(card(id::RAID));
    g.until(P1, Phase::Action);
    let deck = g.size(Loc::Deck(P1));
    g.play(id::CAPITAL_CITY);
    assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Deck(P1)), g.actions()), (0, deck, 2));
}

/// The records take Investment's trash of itself for its own, with Procession in the kingdom.
#[test]
fn the_records_take_investment_s_own_trash_beside_procession() {
    let mut g = game(&["Investment", "Procession"], &[]);
    g.arrange(P0, &[id::INVESTMENT, id::ESTATE, id::COPPER], &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    scene(g, &[card(id::INVESTMENT), card(id::ESTATE), SECOND]);
}

/// A gain from the trash is a gain to Trappers' Lodge.
#[test]
fn the_records_take_the_lodge_offered_at_a_gain_from_the_trash() {
    let mut g = game(&["Lurker", "Underling", "Village"], &["Trappers' Lodge"]);
    g.arrange(P0, &[id::UNDERLING, id::LURKER], &COPPERS, &[], &[]);
    g.drain(id::VILLAGE, 1);
    g.action_phase();
    scene(g, &[card(id::UNDERLING), card(id::LURKER), SECOND]);
}

/// A Forum gained from the trash gives its Buy.
#[test]
fn the_records_count_the_buy_of_a_forum_gained_from_the_trash() {
    let mut g = game(&["Rogue", "Forum"], &[]);
    g.arrange(P0, &[id::ROGUE], &COPPERS, &[], &[]);
    g.drain(id::FORUM, 1);
    g.action_phase();
    scene(g, &[card(id::ROGUE)]);
}

// ---- Investment

const INVESTORS: [&str; 6] = ["Investment", "King's Cache", "Market Square", "Rats", "Feodum", "Astrolabe"];

fn invest(hand: &[CardId], first: CardId) -> Game {
    let mut g = game(&INVESTORS, &[]);
    g.arrange(P0, hand, &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.play(first);
    g
}

#[test]
fn investment_trashes_then_pays_a_coin_or_tokens_for_the_hand() {
    let hand = [id::INVESTMENT, id::GOLD, id::GOLD, id::SILVER, id::ASTROLABE, id::ESTATE, id::ESTATE];
    let mut g = invest(&hand, id::INVESTMENT);
    asked(&g, P0, id::INVESTMENT);
    assert!(!g.legal().contains(&Choice::Stop));
    g.step(card(id::ESTATE));
    assert_eq!(g.legal(), [FIRST, SECOND]);
    let mut coin = g;
    coin.step(FIRST);
    assert_eq!((coin.coins(), coin.vp_tokens(), coin.count(Loc::InPlay(P0), id::INVESTMENT)), (1, [0, 0], 1));
    assert_eq!(coin.seen(P1, Loc::Hand(P0), id::GOLD), 0);
    g.step(SECOND);
    assert_eq!((g.coins(), g.vp_tokens(), g.count(Loc::Trash, id::INVESTMENT)), (0, [3, 0], 1));
    assert_eq!((g.seen(P1, Loc::Hand(P0), id::GOLD), g.seen(P1, Loc::Hand(P0), id::ESTATE)), (2, 1));
    assert!(g.legal().contains(&card(id::GOLD)), "still to play");
}

#[test]
fn investment_with_no_hand_still_asks() {
    let mut g = invest(&[id::INVESTMENT], id::INVESTMENT);
    assert_eq!(g.legal(), [FIRST, SECOND]);
    g.step(SECOND);
    assert_eq!((g.vp_tokens(), g.count(Loc::Trash, id::INVESTMENT), g.coins()), ([0, 0], 1, 0));
}

#[test]
fn investment_three_times_trashes_itself_once() {
    let hand = [id::KINGS_CACHE, id::INVESTMENT, id::ESTATE, id::ESTATE, id::ESTATE, id::GOLD, id::SILVER];
    let mut g = invest(&hand, id::KINGS_CACHE);
    g.step(card(id::INVESTMENT));
    for (answer, vp, coins) in [(SECOND, 2, 0), (SECOND, 2, 0), (FIRST, 2, 1)] {
        g.step(card(id::ESTATE));
        g.step(answer);
        assert_eq!((g.vp_tokens(), g.coins()), ([vp, 0], coins));
    }
    assert_eq!(g.count(Loc::Trash, id::INVESTMENT), 1);
}

/// The Rats draw before the question; Market Square answers the trash of the Investment before
/// the hand is shown.
#[test]
fn investment_and_what_answers_its_trashes() {
    let mut g = invest(&[id::INVESTMENT, id::RATS, id::SILVER], id::INVESTMENT);
    g.step(card(id::RATS));
    assert_eq!((g.size(Loc::Hand(P0)), g.legal()), (2, vec![FIRST, SECOND]));
    g.step(SECOND);
    assert_eq!(g.vp_tokens(), [2, 0], "the Copper drawn counts");

    let mut g = invest(&[id::INVESTMENT, id::MARKET_SQUARE, id::ESTATE, id::SILVER], id::INVESTMENT);
    g.step(card(id::ESTATE));
    assert!(window(&g));
    g.step(Choice::Stop);
    g.step(SECOND);
    assert!(window(&g), "{:?}", g.asks());
    assert_eq!(g.vp_tokens(), [0, 0]);
    g.step(card(id::MARKET_SQUARE));
    assert_eq!((g.vp_tokens(), g.count(Loc::Discard(P0), id::GOLD)), ([1, 0], 1));
    assert_eq!(g.seen(P1, Loc::Hand(P0), id::SILVER), 1);
}

#[test]
fn investment_in_a_possessed_turn_pays_the_possessed_player() {
    let mut g = possessed(&["Investment"], &[id::INVESTMENT, id::ESTATE, id::GOLD, id::SILVER], &COPPERS);
    g.until(P1, Phase::Treasure);
    g.play(id::INVESTMENT);
    g.step(card(id::ESTATE));
    g.step(SECOND);
    assert_eq!((g.vp_tokens(), g.count(Loc::PossessedTrash(P1), id::INVESTMENT)), ([0, 2], 1));
}

#[test]
fn play_all_leaves_the_investment_in_hand() {
    let mut g = game(&INVESTORS, &[]);
    g.arrange(P0, &[id::INVESTMENT, id::COPPER, id::SILVER], &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.step(FIRST);
    assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::INVESTMENT)), (3, 1));
}

// ---- Lurker

const LURKERS: [&str; 10] = [
    "Lurker",
    "Rats",
    "Patrician",
    "Nobles",
    "Market Square",
    "Border Village",
    "Mint",
    "Watchtower",
    "Throne Room",
    "Humble Castle",
];

#[test]
fn lurker_trashes_an_action_of_the_supply_or_gains_one_of_the_trash() {
    let mut g = ready(&LURKERS, &[id::LURKER], &[id::GOLD, id::NOBLES, id::RATS]);
    g.play(id::LURKER);
    assert_eq!((g.actions(), g.legal()), (1, vec![FIRST, SECOND]));
    let mut gain = g;
    g.step(FIRST);
    let want = [
        "Border Village",
        "Lurker",
        "Market Square",
        "Mint",
        "Nobles",
        "Patrician",
        "Rats",
        "Throne Room",
        "Watchtower",
    ];
    assert_eq!(names(&g), want);
    let left = g.count(Loc::Supply, id::NOBLES);
    g.step(card(id::NOBLES));
    assert_eq!((g.count(Loc::Supply, id::NOBLES), g.count(Loc::Trash, id::NOBLES)), (left - 1, 2));
    gain.step(SECOND);
    assert_eq!(names(&gain), ["Nobles", "Rats"]);
    gain.step(card(id::NOBLES));
    assert_eq!((gain.count(Loc::Trash, id::NOBLES), gain.count(Loc::Discard(P0), id::NOBLES)), (0, 1));
}

#[test]
fn lurker_with_no_action_in_the_trash_gains_nothing() {
    let mut g = ready(&LURKERS, &[id::LURKER], &[id::GOLD]);
    g.play(id::LURKER);
    g.step(SECOND);
    assert!(g.size(Loc::Discard(P0)) == 0 && g.past_actions(), "{:?}", g.asks());
}

/// The one who plays Lurker is the one who trashes: the Rats draw for P0 and P0's Market Square
/// answers; P1's does not. In a possessed turn the possessed player does, and the card is no
/// card of theirs, so it stays in the trash.
#[test]
fn what_lurker_trashes_from_the_supply_is_trashed_by_its_player() {
    let mut g = ready(&LURKERS, &[id::LURKER, id::MARKET_SQUARE], &[]);
    g.arrange(P1, &[id::MARKET_SQUARE], &COPPERS, &[], &[]);
    g.play(id::LURKER);
    g.step(FIRST);
    g.step(card(id::RATS));
    assert!(window(&g));
    assert_eq!((g.asks().map(|a| a.0), names(&g)), (Some(P0), vec!["Market Square", "Rats"]));
    g.step(card(id::RATS));
    assert_eq!(g.size(Loc::Hand(P0)), 2);
    g.step(card(id::MARKET_SQUARE));
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.asks().map(|a| a.0)), (1, Some(P0)));
    assert!(!window(&g));

    let mut g = possessed(&LURKERS[..9], &[id::LURKER], &COPPERS);
    let trash = g.count(Loc::Trash, id::RATS);
    let mine = g.size(Loc::Hand(P0));
    g.play(id::LURKER);
    g.step(FIRST);
    g.step(card(id::RATS));
    assert_eq!((g.count(Loc::Trash, id::RATS), g.size(Loc::PossessedTrash(P1))), (trash + 1, 0));
    assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Hand(P0))), (1, mine));
}

#[test]
fn lurker_twice_and_in_a_possessed_turn() {
    let mut g = ready(&LURKERS, &[id::THRONE_ROOM, id::LURKER], &[]);
    g.play(id::THRONE_ROOM);
    if g.asks().map(|a| a.1) == Some(Asker::Card(id::THRONE_ROOM)) {
        g.step(card(id::LURKER));
    }
    g.step(FIRST);
    g.step(card(id::BORDER_VILLAGE));
    g.step(SECOND);
    asked(&g, P0, id::BORDER_VILLAGE);
    g.step(card(id::MINT));
    assert_eq!([id::BORDER_VILLAGE, id::MINT].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);

    let mut g = possessed(&["Lurker", "Chapel", "Village"], &[id::LURKER, id::CHAPEL, id::VILLAGE], &COPPERS);
    g.set_actions(5);
    g.play(id::CHAPEL);
    g.step(card(id::VILLAGE));
    g.close(id::CHAPEL);
    g.play(id::LURKER);
    let mut other = g;
    g.step(SECOND);
    assert_eq!(g.count(Loc::PossessedTrash(P1), id::VILLAGE), 1, "not in the trash");
    other.drain(id::VILLAGE, 1);
    other.step(SECOND);
    assert_eq!([P0, P1].map(|p| other.count(Loc::Discard(p), id::VILLAGE)), [1, 0]);
}

/// The top of a pile of two kinds alone, then the kind under it; an emptied pile is not offered.
#[test]
fn lurker_and_the_top_of_a_pile() {
    let mut g = ready(&LURKERS, &[id::LURKER; 4], &[]);
    g.drain(id::PATRICIAN, 4);
    g.drain(id::RATS, g.count(Loc::Supply, id::RATS));
    g.play(id::LURKER);
    g.step(FIRST);
    assert!(!g.legal().contains(&card(id::RATS)) && !g.legal().contains(&card(id::EMPORIUM)));
    g.step(card(id::PATRICIAN));
    g.play(id::LURKER);
    g.step(FIRST);
    assert!(g.legal().contains(&card(id::EMPORIUM)) && !g.legal().contains(&card(id::PATRICIAN)));
    g.step(card(id::EMPORIUM));
    g.play(id::LURKER);
    g.step(SECOND);
    assert_eq!(names(&g), ["Emporium", "Patrician", "Rats"]);
    let vp = g.vp_tokens();
    g.step(card(id::EMPORIUM));
    assert_eq!((g.count(Loc::Discard(P0), id::EMPORIUM), g.count(Loc::Supply, id::EMPORIUM)), (1, 4));
    assert_eq!(g.vp_tokens(), vp, "fewer than five Actions in play");
}

/// On its owner's turn an inherited Estate is an Action: Lurker trashes it from the Supply and
/// gains it from the trash, and Graverobber trashes it from the hand.
#[test]
fn an_inherited_estate_is_an_action_to_lurker_and_graverobber() {
    let mut g = Game::inheriting(id::LURKER, &[id::ESTATE, id::LURKER], &COPPERS);
    g.play(id::LURKER);
    let mut gain = g;
    g.step(FIRST);
    assert!(g.legal().contains(&card(id::ESTATE)));
    let trash = gain.count(Loc::Trash, id::ESTATE);
    assert!(trash > 0);
    gain.step(SECOND);
    if gain.asks().map(|a| a.1) == Some(Asker::Card(id::LURKER)) {
        gain.step(card(id::ESTATE));
    }
    assert_eq!((gain.count(Loc::Trash, id::ESTATE), gain.count(Loc::Discard(P0), id::ESTATE)), (trash - 1, 1));

    let mut g = game(&["Graverobber", "Lurker"], &[]);
    g.set_heir(P0, id::LURKER);
    g.arrange(P0, &[id::GRAVEROBBER, id::ESTATE], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::GRAVEROBBER);
    g.step(SECOND);
    asked(&g, P0, id::GRAVEROBBER);
    assert!(g.legal().contains(&card(id::DUCHY)) && !g.legal().contains(&card(id::GOLD)));
}

/// Mint gained in the Action phase: the King's Cache that stayed with an Astrolabe is a Treasure
/// in play and no Duration.
#[test]
fn a_mint_gained_in_the_action_phase_trashes_the_treasure_that_stayed() {
    let piles = ["Mint", "King's Cache", "Astrolabe", "Lurker"];
    if Kingdom::from_names(&piles, &[]).is_err() {
        return;
    }
    let mut g = game(&piles, &[]);
    g.arrange(P0, &[id::KINGS_CACHE, id::ASTROLABE], &[id::LURKER; 5], &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.play(id::KINGS_CACHE);
    if g.asks().map(|a| a.1) == Some(Asker::Card(id::KINGS_CACHE)) {
        g.step(card(id::ASTROLABE));
    }
    g.next_turn();
    g.next_turn();
    assert_eq!((g.turn().0, g.coins()), (P0, 3));
    g.drain(id::MINT, 1);
    g.play(id::LURKER);
    g.step(SECOND);
    assert_eq!([id::KINGS_CACHE, id::ASTROLABE].map(|c| g.count(Loc::InPlay(P0), c)), [0, 1]);
}

/// P1 gains a Mint in P0's turn: P1's Treasures in play go, P0's stay.
#[test]
fn a_mint_gained_in_the_other_player_s_turn_reads_its_owner_s_play_area() {
    let mut g = game(&["Mint", "Highway"], &[]);
    g.buy_phase(P0, &[id::SILVER]);
    g.to_play(P1, id::GOLD);
    let mut rng = g.rng;
    g.gain_in_turn(id::MINT, &[P1], &mut rng);
    assert_eq!((g.count(Loc::InPlay(P1), id::GOLD), g.count(Loc::InPlay(P0), id::SILVER)), (0, 1));
}

// ---- Beside the mechanisms that cut into a play

/// An Anvil under King's Cache gains a Mint that costs 4 with Cheap: the Mint takes the Anvil and
/// the King's Cache out of play in the middle of the first play, and the next two go on.
#[test]
fn a_mint_gained_by_an_anvil_trashes_the_card_being_played() {
    let k = Kingdom::from_names(&["Mint", "Anvil", "King's Cache"], &[]).expect("a kingdom");
    let mut g = Game::of(k.with_trait("Cheap", "Mint").expect("a pile that takes it"), Rules::default(), 17);
    let hand = [id::KINGS_CACHE, id::ANVIL, id::SILVER, id::SILVER, id::COPPER, id::COPPER];
    g.arrange(P0, &hand, &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.play(id::SILVER);
    g.play(id::KINGS_CACHE);
    g.step(card(id::ANVIL));
    for (shed, gains) in [(id::COPPER, id::MINT), (id::COPPER, id::SILVER), (id::SILVER, id::SILVER)] {
        asked(&g, P0, id::ANVIL);
        g.step(card(shed));
        g.step(card(gains));
    }
    assert_eq!([id::KINGS_CACHE, id::ANVIL, id::SILVER].map(|c| g.count(Loc::InPlay(P0), c)), [0, 0, 0]);
    assert_eq!([id::KINGS_CACHE, id::ANVIL, id::SILVER].map(|c| g.count(Loc::Trash, c)), [1, 1, 1]);
    assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::MINT)), (5, 1));
}

/// The -1 coin token takes Rogue's two coins down to one and Investment's coin away.
#[test]
fn the_minus_coin_token_meets_rogue_and_investment() {
    let coin = crate::state::Tokens::MINUS_COIN;
    let mut g = ready(&["Rogue", "Investment"], &[id::ROGUE, id::INVESTMENT, id::ESTATE], &[]);
    g.set_tokens(P0, 0, 0, coin);
    let mut other = g;
    g.arrange(P1, &[], &[], &[], &[]);
    g.play(id::ROGUE);
    assert_eq!((g.coins(), g.tokens(P0).2), (1, 0));
    other.until(P0, Phase::Treasure);
    other.play(id::INVESTMENT);
    other.step(card(id::ESTATE));
    other.step(FIRST);
    assert_eq!((other.coins(), other.tokens(P0).2), (0, 0));
}

/// The cards that play a card where it lies play Lurker, Graverobber and Mint.
#[test]
fn the_mouse_and_an_overlord_play_them() {
    for (by, mut g) in commanded_beside(&["Rats"], id::LURKER, &[], &COPPERS) {
        g.step(FIRST);
        let left = g.count(Loc::Supply, id::RATS);
        g.step(card(id::RATS));
        assert_eq!(g.count(Loc::Supply, id::RATS), left - 1, "{}", by.name());
    }
    for (_, mut g) in commanded(id::GRAVEROBBER, &[id::VILLAGE], &COPPERS) {
        g.step(SECOND);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Trash, id::VILLAGE), g.count(Loc::Discard(P0), id::GOLD)), (1, 1));
    }
    for (_, mut g) in commanded(id::MINT, &[id::GOLD], &COPPERS) {
        g.step(card(id::GOLD));
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
    }
}

/// Sewers after the trash of an Investment takes one more card before the hand is shown.
#[test]
fn sewers_acts_before_the_investment_shows_the_hand() {
    let mut g = game(&["Investment"], &["Sewers"]);
    g.own(P0, id::SEWERS);
    g.arrange(P0, &[id::INVESTMENT, id::ESTATE, id::GOLD, id::SILVER], &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.play(id::INVESTMENT);
    g.step(card(id::ESTATE));
    g.step(Choice::Stop);
    g.step(SECOND);
    assert_eq!((g.vp_tokens(), g.seen(P1, Loc::Hand(P0), id::GOLD)), ([0, 0], 0));
    g.step(card(id::SEWERS));
    g.step(card(id::GOLD));
    assert_eq!((g.vp_tokens(), g.seen(P1, Loc::Hand(P0), id::SILVER)), ([1, 0], 1));
}

/// The attacked player's own Market Square and Watchtower act on Rogue's trash and on the Silvers
/// of a Feodum it trashes; the attacker's do not.
#[test]
fn rogue_s_trash_is_the_attacked_player_s() {
    let mut g = ready(&["Rogue", "Market Square", "Feodum"], &[id::ROGUE, id::MARKET_SQUARE], &[]);
    g.arrange(P1, &[id::MARKET_SQUARE], &[id::FEODUM, id::ESTATE], &[], &[]);
    g.play(id::ROGUE);
    assert!(window(&g));
    assert_eq!((g.asks().map(|a| a.0), names(&g)), (Some(P1), vec!["Feodum", "Market Square"]));
    g.step(card(id::MARKET_SQUARE));
    assert_eq!([id::GOLD, id::SILVER].map(|c| g.count(Loc::Discard(P1), c)), [1, 3]);
    assert_eq!(g.size(Loc::Discard(P0)), 0);
}

/// Lurker empties the third pile: the game ends with the turn.
#[test]
fn a_pile_lurker_empties_counts_for_the_end() {
    let mut g = ready(&["Lurker", "Moat", "Village"], &[id::LURKER], &[]);
    for c in [id::VILLAGE, id::DUCHY, id::MOAT] {
        g.drain(c, g.count(Loc::Supply, c) - u8::from(c == id::MOAT));
    }
    let mut kept = g;
    g.play(id::LURKER);
    g.step(FIRST);
    g.step(card(id::MOAT));
    g.next_turn();
    assert!(g.s.decision().is_none(), "over");
    kept.play(id::LURKER);
    kept.step(SECOND);
    kept.step(card(id::VILLAGE));
    kept.next_turn();
    assert!(kept.s.decision().is_some());
}

/// The most windows a Mint opens: every kind of Treasure setup lets into one kingdom beside it, with
/// a Market Square to answer the last. The stack stays within the kingdom's bound.
#[test]
fn a_mint_over_every_treasure_stays_within_the_bound() {
    for tower in [false, true] {
        over_every_treasure(tower);
    }
}

/// With `tower` a Watchtower trashes each Gold a Market Square brings.
fn over_every_treasure(tower: bool) {
    let treasures =
        [id::ANVIL, id::BANK, id::COLLECTION, id::HOARD, id::KINGS_CACHE, id::CRUCIBLE, id::HAREM, id::SILVER_MINE];
    let piles: Vec<&str> = treasures.iter().map(|c| c.name()).chain(["Mint", "Market Square"]).collect();
    let piles = if tower { [&piles[1..], &["Watchtower"]].concat() } else { piles };
    let treasures = &treasures[usize::from(tower)..];
    for land in [&[][..], &["Sewers"], &["Tomb"], &["Sewers", "Tomb"]] {
        let Ok(k) = Kingdom::from_names(&piles, land) else { panic!("refused: {land:?}") };
        let bound = k.stack_bound();
        let mut g = Game::of(k, Rules::default(), 17);
        g.buy_phase(P0, &[id::COPPER, id::SILVER, id::GOLD]);
        for &c in treasures {
            g.to_play(P0, c);
        }
        for _ in 0..3 {
            g.to_hand(P0, id::MARKET_SQUARE);
        }
        g.to_hand(P0, id::ESTATE);
        if tower {
            g.to_hand(P0, id::WATCHTOWER);
        }
        if land.contains(&"Sewers") {
            g.own(P0, id::SEWERS);
        }
        g.add_coins(10);
        g.set_buys(3);
        g.step(card(id::MINT));
        let mut n = 0;
        while g.asks() != Some((P0, Asker::Turn(Phase::Buy), 0)) {
            let c = g.legal().into_iter().find(|&c| c != Choice::Stop).expect("an answer");
            g.step(c);
            n += 1;
            assert!(n < 200);
        }
        println!("{land:?}: {} of {bound}, {n} answers", g.max.stack);
        assert!(g.max.stack <= bound, "{land:?}: {} over {bound}", g.max.stack);
        assert_eq!(g.size(Loc::InPlay(P0)), 0);
    }
}

/// Mint shows the Treasure it copies and no other card of the hand: the worlds swap one held with
/// one of the deck.
#[test]
fn mint_shows_the_treasure_and_no_other_card() {
    let w = worlds(&["Mint", "Village"], id::GOLD, id::PROVINCE, |g, x, y| {
        g.arrange(P0, &[id::MINT, id::VILLAGE, id::SILVER, x], &[id::COPPER, y, id::COPPER], &[], &[]);
        g.action_phase();
        g.set_actions(2);
    });
    unseen(P1, w, &[card(id::MINT), card(id::SILVER)]);
}

/// Five Silvers in play bring five.
#[test]
fn raid_counts_every_silver_in_play() {
    let mut g = buying(&["Moat"], &["Raid"], &[id::SILVER; 5], &[], &[]);
    g.step(card(id::RAID));
    assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 5);
}

/// Small runs of the self-check where the eight cards meet the partners pool 76 lacks: what
/// replays and moves Treasures, what changes a cost, piles of several kinds.
mod small_runs {
    use crate::selfcheck::{run, Agent, Config};

    fn clean(pool: &'static [&'static str], games: u64) {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games, seed: 9172, agent, turn_cap: 400, pool });
            assert_eq!(r.failures(), 0, "{r}");
        }
    }

    /// King's Cache, the Duration Treasures and Mint in every kingdom: the record of what stays in
    /// play fails at game 1502 of the Uniform agent while a Mint leaves the plays King's Cache
    /// added. If setup comes to refuse the three together, this pool has no kingdom and goes.
    #[test]
    fn selfcheck_runs_clean_with_a_mint_beside_king_s_cache() {
        clean(
            &[
                "Mint",
                "King's Cache",
                "Astrolabe",
                "Rope",
                "Lurker",
                "Swindler",
                "Village",
                "Market",
                "Moat",
                "Festival",
            ],
            1600,
        );
    }

    #[test]
    fn selfcheck_runs_clean_with_the_trash_cards_and_what_changes_costs_and_piles() {
        clean(
            &[
                "Mint",
                "Lurker",
                "Graverobber",
                "Rogue",
                "Investment",
                "Feodum",
                "Highway",
                "Bridge",
                "Anvil",
                "Tools",
                "Collection",
                "Horn of Plenty",
                "Overlord",
                "Band of Misfits",
                "Border Village",
                "Skulk",
                "Nomads",
                "Flag Bearer",
                "Settlers",
                "Patrician",
                "Humble Castle",
                "Possession",
                "Familiar",
                "Engineer",
                "Paddock",
                "Watchtower",
                "Market Square",
                "Catacombs",
                "Hunting Grounds",
                "Reckless",
                "Cheap",
                "Tomb",
                "Raid",
                "Maelstrom",
                "Inheritance",
                "Way of the Mouse",
            ],
            1500,
        );
    }
}
