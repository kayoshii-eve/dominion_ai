//! Scenes of the cards of `moved_b.rs`, written from `docs/rules/` alone.

use super::kit::*;
use crate::state::Tokens;
use crate::turn::{GainTo, Step};

const LANDS: [&str; 2] = ["Way of the Seal", "Travelling Fair"];
const PUTTERS: [CardId; 4] = [id::TRACKER, id::TIARA, id::WAY_OF_THE_SEAL, id::TRAVELLING_FAIR];

fn game(piles: &[&str]) -> Game {
    Game::traits(piles, &LANDS, &[])
}

/// Stop, or the first legal choice, while `by` asks.
fn settle(g: &mut Game, by: CardId) {
    while g.asks().is_some_and(|a| a.1 == Asker::Card(by)) {
        let legal = g.legal();
        g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
    }
}

/// Whether the effect of `by` is offered for the card just gained.
fn asked(g: &Game, by: CardId) -> bool {
    g.asks().is_some_and(|a| a.1 == Asker::Card(by) || a.2 == 1) && {
        g.asks().is_some_and(|a| a.1 == Asker::Card(by)) || g.legal().contains(&card(by))
    }
}

fn put(g: &mut Game, by: CardId, yes: bool) {
    assert!(asked(g, by), "{by:?}: {:?} {:?}", g.asks(), g.legal());
    if g.asks().map(|a| a.1) != Some(Asker::Card(by)) {
        g.step(card(by));
    }
    assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(by)));
    g.step(Choice::Mode(u8::from(yes)));
}

/// P0 has the effect of `by` on, `n` times, holds `hand` over `top`, and stands at its Buy decision
/// with 20 coins and 9 Buys.
fn on(by: CardId, n: usize, more: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = game(&[&["Tracker", "Tiara", "Village"], more].concat());
    let maker = match by {
        id::TRACKER => Some(id::TRACKER),
        id::TIARA => Some(id::TIARA),
        id::WAY_OF_THE_SEAL => Some(id::VILLAGE),
        _ => None,
    };
    let made = vec![maker; n].into_iter().flatten().collect::<Vec<_>>();
    g.arrange(P0, &[&made[..], hand].concat(), top, &[], &[]);
    g.action_phase();
    g.set_actions(9);
    for _ in 0..n {
        match by {
            id::TRACKER => {
                g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
                g.play(id::TRACKER);
                if g.legal().contains(&card(id::WAY_OF_THE_SEAL)) {
                    g.step(Choice::Stop);
                }
            }
            id::WAY_OF_THE_SEAL => {
                g.play(id::VILLAGE);
                g.step(card(id::WAY_OF_THE_SEAL));
            }
            id::TIARA => {
                g.until(P0, Phase::Treasure);
                g.play(id::TIARA);
                if g.asks().map(|a| a.1) == Some(Asker::Card(id::TIARA)) {
                    g.step(Choice::Stop);
                }
            }
            _ => {}
        }
    }
    g.until(P0, Phase::Buy);
    g.add_coins(20);
    if by == id::TRAVELLING_FAIR {
        for _ in 0..n {
            g.play(id::TRAVELLING_FAIR);
        }
    }
    g.set_buys(9);
    g
}

fn gain(g: &mut Game, player: Player, c: CardId, to: GainTo) {
    let card = g.slot(c);
    g.run_steps(&[Step::Gain { player, card, to, own: true, bought: false }]);
}

fn quiet(g: &Game) -> bool {
    g.asks().is_some_and(|a| matches!(a.1, Asker::Turn(_)) && a.2 == 0)
}

/// Each gain of the turn is asked about once, wherever the card goes; the other player sees both
/// places. The next turns ask nothing.
#[test]
fn each_gain_may_go_onto_the_deck_from_where_it_lies() {
    for by in PUTTERS {
        let more = ["Ghost Town", "Night Watchman"];
        for (c, home) in [
            (id::SILVER, Loc::Discard(P0)),
            (id::ESTATE, Loc::Discard(P0)),
            (id::GHOST_TOWN, Loc::Hand(P0)),
            (id::NIGHT_WATCHMAN, Loc::Hand(P0)),
        ] {
            for yes in [false, true] {
                let mut g = on(by, 1, &more, &[], &[id::COPPER; 6]);
                g.step(card(c));
                assert_eq!((g.count(home, c), g.count(Loc::Deck(P0), c)), (1, 0));
                put(&mut g, by, yes);
                assert!(quiet(&g), "{by:?} {c:?}: asked again {:?}", g.asks());
                let there = (g.count(home, c), g.count(Loc::Deck(P0), c));
                assert_eq!(there, if yes { (0, 1) } else { (1, 0) }, "{by:?} {c:?}");
                assert_eq!(g.s.known_top(P0, 0).map(|k| g.s.id(k)) == Some(c), yes);
                assert_eq!(g.seen(P1, Loc::Deck(P0), c), u8::from(yes));
                g.step(card(id::SILVER));
                put(&mut g, by, true);
                assert_eq!(g.s.known_top(P0, 0).map(|k| g.s.id(k)), Some(id::SILVER));
                for _ in 0..2 {
                    g.next_turn();
                    gain(&mut g, P0, id::SILVER, GainTo::Discard);
                    assert!(quiet(&g), "{by:?}: a later turn asks {:?}", g.asks());
                }
            }
        }
    }
}

/// The other player's gain in this turn is not the player's.
#[test]
fn the_other_player_s_gain_is_not_asked_about() {
    for by in PUTTERS {
        let mut g = on(by, 1, &[], &[], &[id::COPPER; 6]);
        gain(&mut g, P1, id::CURSE, GainTo::Discard);
        assert!(quiet(&g), "{by:?}: {:?}", g.asks());
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 1);
    }
}

/// A Watchtower beside it, in both orders: what one has moved the other does not move, though another
/// copy lies in the same place.
#[test]
fn beside_a_watchtower() {
    let tower = card(id::WATCHTOWER);
    for by in PUTTERS {
        for c in [id::SILVER, id::GHOST_TOWN] {
            let start = || {
                let mut g =
                    on(by, 1, &["Watchtower", "Ghost Town"], &[id::WATCHTOWER, id::GHOST_TOWN], &[id::COPPER; 6]);
                g.step(card(id::SILVER));
                put(&mut g, by, false);
                g.step(Choice::Stop);
                g.step(card(c));
                assert!(asked(&g, by) && g.legal().contains(&tower), "{by:?}: {:?}", g.legal());
                g
            };
            for to in [0, 1] {
                let mut g = start();
                let trash = g.count(Loc::Trash, c);
                g.step(tower);
                g.step(Choice::Mode(to));
                assert!(quiet(&g), "{by:?} after the Watchtower: {:?} {:?}", g.asks(), g.legal());
                assert_eq!((g.count(Loc::Trash, c) - trash, g.count(Loc::Deck(P0), c)), (1 - to, to));
            }
            let mut g = start();
            put(&mut g, by, true);
            assert!(quiet(&g), "{by:?} then the Watchtower: {:?} {:?}", g.asks(), g.legal());
            assert_eq!(g.count(Loc::Deck(P0), c), 1);
            let mut g = start();
            put(&mut g, by, false);
            assert_eq!(offered(&g.legal()), [None, Some("Watchtower")], "{by:?}");
            g.step(tower);
            g.step(Choice::Mode(1));
            assert_eq!((quiet(&g), g.count(Loc::Deck(P0), c)), (true, 1));
        }
    }
}

/// Two of the four at once, in every pair.
#[test]
fn beside_each_other() {
    for by in [id::TRACKER, id::TIARA, id::WAY_OF_THE_SEAL] {
        for first in [true, false] {
            let mut g = on(by, 1, &[], &[], &[id::COPPER; 6]);
            g.play(id::TRAVELLING_FAIR);
            g.step(card(id::SILVER));
            let (a, b) = if first { (by, id::TRAVELLING_FAIR) } else { (id::TRAVELLING_FAIR, by) };
            assert!(asked(&g, a) && asked(&g, b), "{a:?} {b:?} {:?}", g.legal());
            let mut no = g;
            put(&mut g, a, true);
            assert!(quiet(&g), "{a:?} then {b:?}: {:?}", g.asks());
            assert_eq!((g.count(Loc::Deck(P0), id::SILVER), g.size(Loc::Discard(P0))), (1, 0));
            put(&mut no, a, false);
            put(&mut no, b, true);
            assert_eq!((quiet(&no), no.count(Loc::Deck(P0), id::SILVER)), (true, 1));
        }
    }
}

/// Q-0540: the effect made twice asks twice after a no and once after a yes.
#[test]
fn made_twice_it_asks_twice_after_a_no() {
    for by in PUTTERS {
        let mut g = on(by, 2, &[], &[], &[id::COPPER; 6]);
        g.step(card(id::SILVER));
        let mut yes = g;
        put(&mut yes, by, true);
        assert!(quiet(&yes), "{by:?} {:?}", yes.asks());
        put(&mut g, by, false);
        put(&mut g, by, false);
        assert!(quiet(&g), "{by:?} {:?}", g.asks());
        assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 1);
    }
}

/// Q-0541: a card gained onto the deck stays there on a yes and may still be moved. One that another
/// card covers is out of reach.
#[test]
fn a_card_gained_onto_the_deck() {
    for by in PUTTERS {
        let mut g = on(by, 1, &["Watchtower"], &[id::WATCHTOWER], &[id::COPPER; 6]);
        gain(&mut g, P0, id::SILVER, GainTo::DeckTop);
        put(&mut g, by, true);
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Deck(P0), id::SILVER)), (7, 1), "{by:?}");
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!((quiet(&g), g.size(Loc::Deck(P0)), g.count(Loc::Deck(P0), id::SILVER)), (true, 6, 0), "{by:?}");
    }
}

/// The second Port and the listeners of a purchase act beside the question, in the player's order.
#[test]
fn beside_the_card_s_own_trigger_and_another_listener() {
    for by in PUTTERS {
        let mut g = on(by, 1, &["Port", "Hoard"], &[id::HOARD], &[id::COPPER; 6]);
        g.step(card(id::PORT));
        assert!(asked(&g, by) && g.legal().contains(&card(id::PORT)), "{by:?} {:?}", g.legal());
        put(&mut g, by, true);
        // The second Port has its own question.
        if !g.asks().is_some_and(|a| a.1 == Asker::Card(by)) && g.legal().contains(&card(id::PORT)) {
            g.step(card(id::PORT));
        }
        assert_eq!((g.count(Loc::Deck(P0), id::PORT), g.count(Loc::Discard(P0), id::PORT)), (1, 1), "{by:?}");
        put(&mut g, by, true);
        assert_eq!((quiet(&g), g.count(Loc::Deck(P0), id::PORT)), (true, 2), "{by:?}");
    }
}

/// In a possessed turn the possessor gains: neither player's effect asks.
#[test]
fn in_a_possessed_turn_no_gain_is_asked_about() {
    for by in PUTTERS {
        let mut g = Game::traits(&["Tracker", "Tiara", "Village", "Possession", "Ghost Town"], &LANDS, &[]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.step(Choice::Stop);
        let maker = match by {
            id::TRACKER => id::TRACKER,
            id::TIARA => id::TIARA,
            _ => id::VILLAGE,
        };
        g.arrange(P1, &[maker], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.action_phase();
        assert_eq!((g.turn().0, g.turn().1, g.actor()), (P1, TurnKind::Possessed, Some(P0)));
        g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
        if by == id::TIARA {
            g.until(P1, Phase::Treasure);
            g.play(id::TIARA);
            settle(&mut g, id::TIARA);
        } else if by != id::TRAVELLING_FAIR {
            g.play(maker);
            g.step(if by == id::TRACKER { Choice::Stop } else { card(by) });
        }
        g.until(P1, Phase::Buy);
        g.add_coins(9);
        if by == id::TRAVELLING_FAIR {
            g.play(by);
        }
        g.set_buys(3);
        g.step(card(id::GHOST_TOWN));
        assert!(quiet(&g), "{by:?}: {:?}", g.asks());
        assert_eq!((g.count(Loc::Hand(P0), id::GHOST_TOWN), g.count(Loc::Deck(P0), id::GHOST_TOWN)), (1, 0));
        g.step(card(id::SILVER));
        assert_eq!((quiet(&g), g.count(Loc::Discard(P0), id::SILVER)), (true, 1), "{by:?}");
    }
}

/// Coins, Boons and questions of Tracker by the way it is played.
#[test]
fn tracker_in_every_way_of_playing_it() {
    for &host in Host::of(id::TRACKER) {
        let mut g = hosted(host, id::TRACKER, &[], &[]);
        for _ in 1..host.plays() {
            while host == Host::Carriage && !g.legal().contains(&card(id::ROYAL_CARRIAGE)) {
                let legal = g.legal();
                g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            }
            host.again(&mut g);
        }
        while !quiet(&g) {
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        let taken = g.boon_discard().len() + g.boons_kept(P0).len();
        assert_eq!(taken, usize::from(host.plays()), "{host:?}");
        gain(&mut g, P0, id::DUCHY, GainTo::Discard);
        for _ in 0..host.plays() {
            put(&mut g, id::TRACKER, false);
        }
        assert!(quiet(&g), "{host:?} {:?}", g.asks());
    }
    for (by, g) in commanded(id::TRACKER, &[], &[id::COPPER; 12]) {
        let mut g = g;
        while !quiet(&g) {
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        assert_eq!(g.boon_discard().len() + g.boons_kept(P0).len(), 1, "{by:?}");
        gain(&mut g, P0, id::DUCHY, GainTo::Discard);
        put(&mut g, id::TRACKER, true);
        assert_eq!(g.count(Loc::Deck(P0), id::DUCHY), 1, "{by:?}");
    }
}

/// Q-0113, reading A: the gain of its own Boon too, a Will-o'-Wisp from outside the Supply among them.
#[test]
fn tracker_reaches_the_gain_of_its_own_boon() {
    for (boon, c) in [(id::THE_MOUNTAINS_GIFT, id::SILVER), (id::THE_SWAMPS_GIFT, id::WILL_O_WISP)] {
        let mut g = Game::new(&["Tracker"]);
        g.arrange(P0, &[id::TRACKER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.set_boons(&[boon], &[]);
        g.play(id::TRACKER);
        assert_eq!((g.coins(), g.buys()), (1, 1));
        assert_eq!(g.count(Loc::Discard(P0), c), 1);
        put(&mut g, id::TRACKER, true);
        assert_eq!((g.count(Loc::Deck(P0), c), g.size(Loc::Discard(P0))), (1, 0));
    }
}

/// A Way in place of Tracker's play: its coin alone, no Boon, and the Way's own effect.
#[test]
fn way_of_the_seal_in_place_of_the_play() {
    for c in [id::TRACKER, id::VILLAGE, id::SMITHY, id::CARAVAN] {
        for token in [0, Tokens::MINUS_COIN] {
            let mut g = game(&["Tracker", "Village", "Smithy", "Caravan"]);
            g.arrange(P0, &[c], &[id::COPPER; 6], &[], &[]);
            g.set_tokens(P0, 0, 0, token);
            g.action_phase();
            let boons = g.boon_deck().len();
            g.play(c);
            g.step(card(id::WAY_OF_THE_SEAL));
            assert_eq!((g.coins(), g.actions(), g.buys()), (u16::from(token == 0), 0, 1), "{c:?}");
            assert_eq!((g.size(Loc::Hand(P0)), g.boon_deck().len(), g.tokens(P0).2), (0, boons, 0), "{c:?}");
            gain(&mut g, P0, id::SILVER, GainTo::Discard);
            put(&mut g, id::WAY_OF_THE_SEAL, true);
            assert!(quiet(&g), "{c:?}");
        }
    }
}

/// The -1 coin token takes the coin of Tracker and of Pouch.
#[test]
fn the_coin_token_takes_the_one_coin() {
    let mut g = Game::new(&["Tracker"]);
    g.arrange(P0, &[id::TRACKER, id::POUCH], &[id::COPPER; 6], &[], &[]);
    g.set_tokens(P0, 0, 0, Tokens::MINUS_COIN);
    g.action_phase();
    g.set_boons(&[id::THE_SEAS_GIFT], &[]);
    let mut pouch = g;
    g.play(id::TRACKER);
    assert_eq!((g.coins(), g.tokens(P0).2), (0, 0));
    pouch.until(P0, Phase::Treasure);
    pouch.play(id::POUCH);
    assert_eq!((pouch.coins(), pouch.buys(), pouch.tokens(P0).2), (0, 2, 0));
}

/// A Copper of each starting deck is a Pouch, another a Cursed Gold; the Boons and the Will-o'-Wisps are
/// there, for a Tracker aside for Way of the Mouse too.
#[test]
fn tracker_s_setup() {
    let all = |g: &Game, p: Player, c: CardId| g.count(Loc::Hand(p), c) + g.count(Loc::Deck(p), c);
    let kingdoms = [
        (Game::new(&["Tracker"]), 6, 0),
        (Game::new(&["Tracker", "Pooka"]), 5, 1),
        (Game::mouse(&["Village"], "Tracker", Rules::default(), 17), 6, 0),
    ];
    for (g, coppers, golds) in kingdoms {
        for p in [P0, P1] {
            assert_eq!((all(&g, p, id::COPPER), all(&g, p, id::POUCH), all(&g, p, id::ESTATE)), (coppers, 1, 3));
            if golds > 0 {
                assert_eq!(all(&g, p, id::CURSED_GOLD), golds);
            }
        }
        assert_eq!((g.boon_deck().len(), g.count(Loc::Supply, id::WILL_O_WISP)), (12, 12));
        assert_eq!(g.count(Loc::Supply, id::POUCH), 0);
    }
}

fn treasures(more: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = Game::new(&[&["Tiara"], more].concat());
    g.arrange(P0, hand, top, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g
}

/// A Buy and no coin; a Treasure of the hand twice, or none. It is one card in play.
#[test]
fn tiara_plays_a_treasure_twice_or_none() {
    let mut g = treasures(&[], &[id::TIARA, id::GOLD, id::ESTATE, id::COPPER], &[]);
    let mut all = g;
    all.step(Choice::Mode(0));
    assert_eq!((all.coins(), all.count(Loc::Hand(P0), id::TIARA)), (4, 1), "play all leaves it");
    g.play(id::TIARA);
    assert_eq!((g.coins(), g.buys(), g.asks()), (0, 2, Some((P0, Asker::Card(id::TIARA), g.asks().unwrap().2))));
    let mut legal = offered(&g.legal());
    legal.sort();
    assert_eq!(legal, [None, Some("Copper"), Some("Gold")]);
    let mut none = g;
    none.step(Choice::Stop);
    assert_eq!((none.coins(), none.asks()), (0, Some((P0, Asker::Turn(Phase::Treasure), 0))));
    g.play(id::GOLD);
    assert_eq!((g.coins(), g.buys(), g.count(Loc::InPlay(P0), id::GOLD), g.played(id::GOLD)), (6, 2, 1, 2));
    g.play(id::COPPER);
    assert_eq!(g.coins(), 7);
}

#[test]
fn tiara_on_tiara_plays_two_treasures_twice() {
    let mut g = treasures(&[], &[id::TIARA, id::TIARA, id::GOLD, id::GOLD, id::GOLD], &[]);
    g.play(id::TIARA);
    g.play(id::TIARA);
    g.play(id::GOLD);
    g.play(id::GOLD);
    assert_eq!((g.coins(), g.buys(), g.count(Loc::Hand(P0), id::GOLD)), (12, 4, 1));
    assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
    g.until(P0, Phase::Buy);
    g.step(card(id::DUCHY));
    for _ in 0..3 {
        put(&mut g, id::TIARA, false);
    }
    assert!(quiet(&g));
}

/// The Treasures that count, that listen, that leave play or stay, played twice.
#[test]
fn tiara_on_treasures_with_more_than_coins() {
    let mut g = treasures(&["Bank"], &[id::TIARA, id::BANK], &[]);
    g.play(id::TIARA);
    g.play(id::BANK);
    assert_eq!(g.coins(), 4, "itself and Tiara, twice");

    let mut g = treasures(&["Hoard", "Collection"], &[id::TIARA, id::TIARA, id::HOARD, id::COLLECTION], &[]);
    g.play(id::TIARA);
    g.play(id::HOARD);
    g.play(id::TIARA);
    g.play(id::COLLECTION);
    assert_eq!((g.coins(), g.buys()), (8, 5));
    g.until(P0, Phase::Buy);
    g.step(card(id::ESTATE));
    while !quiet(&g) {
        let legal = g.legal();
        let hoard = card(id::HOARD);
        g.step(if legal.contains(&hoard) { hoard } else { legal[0] });
    }
    assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 2);

    // Each Coin of the Realm play gives its coin; the card lies on the mat from the first.
    let mut g = treasures(&["Coin of the Realm"], &[id::TIARA, id::COIN_OF_THE_REALM], &[]);
    g.play(id::TIARA);
    g.play(id::COIN_OF_THE_REALM);
    assert_eq!((g.coins(), g.count(Loc::Tavern(P0), id::COIN_OF_THE_REALM)), (2, 1));

    let mut g = treasures(&["Idol"], &[id::TIARA, id::IDOL], &[id::COPPER; 9]);
    g.set_boons(&[id::THE_SEAS_GIFT, id::THE_FIELDS_GIFT], &[]);
    g.play(id::TIARA);
    g.play(id::IDOL);
    assert_eq!((g.coins(), g.size(Loc::Hand(P0)), g.count(Loc::Discard(P1), id::CURSE)), (5, 1, 0), "two Boons");

    let mut g = treasures(&["Horn of Plenty"], &[id::TIARA, id::HORN_OF_PLENTY], &[id::COPPER; 6]);
    g.play(id::TIARA);
    g.play(id::HORN_OF_PLENTY);
    g.step(card(id::ESTATE));
    put(&mut g, id::TIARA, true);
    assert_eq!((g.count(Loc::Trash, id::HORN_OF_PLENTY), g.count(Loc::Deck(P0), id::ESTATE)), (1, 1));
    let mut legal = offered(&g.legal());
    legal.sort();
    assert_eq!(legal, [Some("Copper"), Some("Curse")], "one name in play");
}

/// A Duration Treasure played twice keeps Tiara in play with it, and pays twice next turn.
#[test]
fn tiara_stays_with_a_duration_treasure() {
    for (c, stays) in [(id::ASTROLABE, 1), (id::GOLD, 0)] {
        let mut g = treasures(&["Astrolabe"], &[id::TIARA, c], &[id::COPPER; 20]);
        g.play(id::TIARA);
        g.play(c);
        g.next_turn();
        assert_eq!([id::TIARA, c].map(|x| g.count(Loc::InPlay(P0), x)), [stays; 2], "{c:?}");
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, 2 * u16::from(stays), 1 + 2 * stays));
        gain(&mut g, P0, id::SILVER, GainTo::Discard);
        assert!(quiet(&g), "the effect ended with its turn");
        g.next_turn();
        assert_eq!([id::TIARA, c].map(|x| g.count(Loc::InPlay(P0), x)), [0; 2], "{c:?}");
    }
}

/// King's Cache played twice plays two Treasures three times each; a Cursed Gold gains a Curse at each
/// play, and Tiara is asked for each.
#[test]
fn tiara_on_king_s_cache_and_on_a_treasure_that_gains() {
    let mut g = treasures(&["King's Cache"], &[id::TIARA, id::KINGS_CACHE, id::GOLD, id::SILVER, id::GOLD], &[]);
    g.play(id::TIARA);
    g.play(id::KINGS_CACHE);
    g.play(id::GOLD);
    g.play(id::SILVER);
    assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::GOLD)), (15, 1));

    let mut g = treasures(&["Pooka"], &[id::TIARA, id::CURSED_GOLD], &[id::COPPER; 6]);
    g.play(id::TIARA);
    g.play(id::CURSED_GOLD);
    for _ in 0..2 {
        put(&mut g, id::TIARA, true);
    }
    assert_eq!((g.coins(), g.count(Loc::Deck(P0), id::CURSE), g.size(Loc::Discard(P0))), (6, 2, 0));

    let mut g = treasures(&["Anvil"], &[id::TIARA, id::ANVIL, id::COPPER, id::COPPER], &[id::COPPER; 6]);
    g.play(id::TIARA);
    g.play(id::ANVIL);
    for _ in 0..2 {
        g.step(card(id::COPPER));
        g.step(card(id::SILVER));
        put(&mut g, id::TIARA, true);
    }
    assert_eq!((g.coins(), g.count(Loc::Deck(P0), id::SILVER), g.count(Loc::Discard(P0), id::COPPER)), (2, 2, 2));
}

/// Tiaras under Tiaras, ten of them, then a purchase that every one of the nineteen plays asks about:
/// under setup's bounds.
#[test]
fn ten_tiaras_stay_under_the_bounds() {
    let piles = ["Tiara", "Watchtower", "King's Cache"];
    let bounds = Game::new(&piles).bounds(&piles);
    let mut g = Game::new(&piles);
    let hand = [vec![id::TIARA; 10], vec![id::KINGS_CACHE; 3], vec![id::GOLD; 4], vec![id::WATCHTOWER]].concat();
    g.arrange(P0, &hand, &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    let order = [id::TIARA, id::KINGS_CACHE, id::GOLD];
    while g.asks().map(|a| a.1) != Some(Asker::Turn(Phase::Buy)) {
        let next = order.into_iter().map(card).find(|c| g.legal().contains(c));
        g.step(next.unwrap_or(Choice::Stop));
    }
    g.until(P0, Phase::Buy);
    g.step(card(id::PROVINCE));
    let mut asked_ = 0;
    while !quiet(&g) {
        if g.legal().contains(&card(id::TIARA)) {
            g.step(card(id::TIARA));
        }
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::TIARA)));
        g.step(Choice::Mode(0));
        asked_ += 1;
        if offered(&g.legal()) == [None, Some("Watchtower")] {
            g.step(Choice::Stop);
        }
    }
    assert_eq!(asked_, 19);
    assert_eq!(g.buys(), 19);
    let max = [g.max.stack, g.max.pending, g.max.records].map(usize::from);
    assert!(max[0] <= bounds.0 && max[1] <= bounds.1, "{max:?} over {bounds:?}");
}

/// Declining Tiara's play shows the other player nothing of the hand.
#[test]
fn a_declined_treasure_is_not_shown() {
    let mut pair = worlds(&["Tiara"], id::GOLD, id::PROVINCE, |g, x, y| {
        g.arrange(P0, &[id::TIARA, x], &[id::COPPER, id::COPPER, y], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::TIARA);
        settle(g, id::TIARA);
        g.until(P0, Phase::Buy);
    });
    let [a, b] = &mut pair;
    assert!(a.s.observe(P1) == b.s.observe(P1));
}

const FIVE: [CardId; 6] = [id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::CURSE, id::DUCHY];

fn night(more: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
    let mut g = Game::new(&[&["Night Watchman"], more].concat());
    g.arrange(P0, hand, top, &[], discard);
    g.action_phase();
    assert!(!g.legal().contains(&card(id::NIGHT_WATCHMAN)));
    g.until(P0, Phase::Night);
    g
}

/// Discards `out`, then puts the rest back so that `back` lies from the top down.
fn watch(g: &mut Game, out: &[CardId], back: &[CardId]) {
    for &c in out {
        g.step(card(c));
    }
    let picking = g.asks().is_some_and(|a| a.1 == Asker::Card(id::NIGHT_WATCHMAN) && a.2 == 0);
    if !back.is_empty() && picking {
        g.step(Choice::Stop);
    }
    for &c in back {
        if g.asks().map(|a| a.1) == Some(Asker::Card(id::NIGHT_WATCHMAN)) {
            g.step(card(c));
        }
    }
}

fn top(g: &Game, n: u8) -> Vec<CardId> {
    (0..n).filter_map(|i| g.s.known_top(P0, i)).map(|k| g.s.id(k)).collect()
}

#[test]
fn night_watchman_discards_any_and_orders_the_rest() {
    let twice = [id::NIGHT_WATCHMAN, id::NIGHT_WATCHMAN];
    let mut g = night(&[], &twice, &FIVE, &[]);
    g.play(id::NIGHT_WATCHMAN);
    let hidden = g.known(P1, Loc::Deck(P0));
    assert_eq!((hidden, g.size(Loc::Hand(P0))), (0, 1));
    let mut legal = offered(&g.legal());
    legal.sort();
    assert_eq!(legal, [None, Some("Copper"), Some("Curse"), Some("Estate"), Some("Gold"), Some("Silver")]);
    watch(&mut g, &[id::ESTATE, id::CURSE], &[id::GOLD, id::SILVER, id::COPPER]);
    assert_eq!((top(&g, 3), g.size(Loc::Discard(P0))), (vec![id::GOLD, id::SILVER, id::COPPER], 2));
    assert_eq!(g.known(P1, Loc::Discard(P0)), 1, "one of the two on top");
    g.play(id::NIGHT_WATCHMAN);
    let mut legal = offered(&g.legal());
    legal.sort();
    // Four are left, so that the two discarded are shuffled under them and one is looked at.
    assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (6, 0));
    assert!(legal.contains(&Some("Duchy")) && legal.len() == 6, "{legal:?}");
}

/// A short deck is refilled first, one card short of five is looked at too, and none asks nothing.
#[test]
fn night_watchman_with_a_short_deck() {
    let watchman = [id::NIGHT_WATCHMAN];
    let mut g = night(&[], &[id::NIGHT_WATCHMAN; 2], &[id::GOLD, id::GOLD], &[id::ESTATE; 5]);
    g.play(id::NIGHT_WATCHMAN);
    for _ in 0..3 {
        g.step(card(id::ESTATE));
    }
    assert_eq!((g.size(Loc::Discard(P0)), top(&g, 2), g.size(Loc::Deck(P0))), (3, vec![id::GOLD; 2], 4));
    let mut g = night(&[], &[id::NIGHT_WATCHMAN; 2], &[id::GOLD, id::GOLD], &[id::ESTATE]);
    g.play(id::NIGHT_WATCHMAN);
    watch(&mut g, &[id::ESTATE], &[id::GOLD]);
    assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (1, 2));
    let mut g = night(&[], &watchman, &[], &[]);
    let turn = g.turn().2;
    g.play(id::NIGHT_WATCHMAN);
    assert_eq!(g.turn().2, turn + 1);
}

/// The cards discarded go together; a Tunnel among them acts before the rest is put back, so that the
/// Gold put on the deck lies under them (W10).
#[test]
fn a_tunnel_night_watchman_discards_under_a_tracker() {
    let looked = [id::TUNNEL, id::SILVER, id::ESTATE, id::SILVER, id::ESTATE, id::DUCHY];
    let mut g = Game::new(&["Night Watchman", "Tunnel", "Tracker"]);
    g.arrange(P0, &[id::TRACKER, id::NIGHT_WATCHMAN], &looked, &[], &[]);
    g.action_phase();
    g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
    g.play(id::TRACKER);
    g.until(P0, Phase::Night);
    g.play(id::NIGHT_WATCHMAN);
    for c in [id::ESTATE, id::ESTATE, id::TUNNEL] {
        if g.legal().contains(&card(c)) {
            g.step(card(c));
        }
    }
    if !g.legal().contains(&card(id::TUNNEL)) {
        g.step(Choice::Stop);
    }
    assert_eq!(offered(&g.legal()), [None, Some("Tunnel")], "{:?}", g.asks());
    g.step(card(id::TUNNEL));
    put(&mut g, id::TRACKER, true);
    let turn = g.turn().2;
    while g.turn().2 == turn && !quiet(&g) {
        g.step(g.legal()[0]);
    }
    // The next hand holds them all.
    assert_eq!(g.turn().0, P1);
    let hand = [id::SILVER, id::GOLD, id::DUCHY].map(|c| g.count(Loc::Hand(P0), c));
    assert_eq!(hand, [2, 1, 1]);
}

/// Bought, it is in hand for the same Night, and an effect that puts it on the deck takes it away.
#[test]
fn both_night_cards_come_to_the_hand() {
    for c in [id::NIGHT_WATCHMAN, id::GHOST_TOWN] {
        let mut g = Game::new(&["Night Watchman", "Ghost Town"]);
        g.buy_phase(P0, &[id::GOLD]);
        g.step(card(c));
        assert_eq!((g.count(Loc::Hand(P0), c), g.seen(P1, Loc::Hand(P0), c)), (1, 1));
        g.until(P0, Phase::Night);
        g.play(c);
        settle(&mut g, c);
        gain(&mut g, P0, c, GainTo::Discard);
        assert_eq!(g.count(Loc::Hand(P0), c), 1, "in the other player's turn");
        assert_eq!(g.turn().0, P1);
        gain(&mut g, P1, c, GainTo::DeckTop);
        assert_eq!((g.count(Loc::Deck(P1), c), g.count(Loc::Hand(P1), c)), (1, 0));
    }
}

/// The possessor sees the cards looked at and chooses; they are the possessed player's.
#[test]
fn night_watchman_in_a_possessed_turn() {
    let mut g = possessed(&["Night Watchman"], &[id::NIGHT_WATCHMAN], &FIVE);
    g.until(P1, Phase::Night);
    g.play(id::NIGHT_WATCHMAN);
    assert_eq!((g.asks().map(|a| a.0), g.actor()), (Some(P1), Some(P0)));
    assert_eq!(g.known(P0, Loc::Deck(P1)), 5);
    watch(&mut g, &[id::ESTATE], &[id::GOLD, id::SILVER, id::COPPER, id::CURSE]);
    assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));
    assert_eq!(g.count(Loc::Hand(P1), id::DUCHY), 1, "the four put back and the one under them");
}

/// The cards kept, their order and the discards under the top one are the player's alone.
#[test]
fn what_night_watchman_shows() {
    let build = |g: &mut Game, x, y| {
        let top = [x, y, id::ESTATE, id::ESTATE, id::CURSE, id::COPPER];
        g.arrange(P0, &[id::NIGHT_WATCHMAN, id::NIGHT_WATCHMAN], &top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::NIGHT_WATCHMAN);
    };
    // The same look in both worlds, put back in two orders.
    let [mut a, mut b] = worlds(&["Night Watchman"], id::GOLD, id::SILVER, build);
    let [x, y] = [id::GOLD, id::SILVER].map(card);
    for g in [&mut a, &mut b] {
        // The last kind on offer ends the pick.
        g.step(card(id::CURSE));
        assert_eq!(g.known(P1, Loc::Deck(P0)), 0);
    }
    assert!(a.s.observe(P1) == b.s.observe(P1));
    a.step(x);
    b.step(y);
    assert!(a.s.observe(P1) == b.s.observe(P1), "the order shows");
    // Gold or Silver among the five, the other in the hand.
    let pair = worlds(&["Night Watchman"], id::GOLD, id::SILVER, |g, x, y| {
        let top = [x, id::ESTATE, id::ESTATE, id::CURSE, id::COPPER, id::COPPER];
        g.arrange(P0, &[id::NIGHT_WATCHMAN, id::NIGHT_WATCHMAN, y], &top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::NIGHT_WATCHMAN);
    });
    let picks = [[x, card(id::ESTATE), card(id::CURSE)], [y, card(id::ESTATE), card(id::CURSE)]];
    let [mut a, mut b] = pair;
    for i in 0..3 {
        assert!(a.s.observe(P1) == b.s.observe(P1), "pick {i} shows");
        if a.turn().2 != 1 {
            break;
        }
        a.step(picks[0][i]);
        b.step(picks[1][i]);
    }
    assert!(a.s.observe(P1) == b.s.observe(P1) || a.top_of_discard(P0) != b.top_of_discard(P0));
    assert_eq!(a.known(P1, Loc::Discard(P0)), 1);
}

/// A card and an Action at the start of the next turn, for each; in play until its Clean-up.
#[test]
fn ghost_town_acts_at_the_next_turn() {
    for n in 1..=2u8 {
        let mut g = Game::new(&["Ghost Town"]);
        g.arrange(P0, &vec![id::GHOST_TOWN; n.into()], &[id::COPPER; 5], &[id::SILVER; 16], &[]);
        g.action_phase();
        assert!(!g.legal().contains(&card(id::GHOST_TOWN)));
        g.until(P0, Phase::Night);
        for _ in 0..n {
            g.play(id::GHOST_TOWN);
        }
        assert_eq!((g.turn().0, g.count(Loc::InPlay(P0), id::GHOST_TOWN)), (P1, n));
        g.next_turn();
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.actions()), (n, 1 + n));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::GHOST_TOWN), g.count(Loc::Discard(P0), id::GHOST_TOWN)), (0, n));
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (5, 1), "once");
    }
}

/// The next turn may be an Outpost turn; its draw shuffles; the -1 Card token takes it, and the Action stays.
#[test]
fn ghost_town_s_next_turn() {
    let mut g = Game::new(&["Ghost Town", "Outpost"]);
    g.arrange(P0, &[id::OUTPOST, id::GHOST_TOWN], &[id::COPPER; 9], &[], &[]);
    g.action_phase();
    g.play(id::OUTPOST);
    g.until(P0, Phase::Night);
    g.play(id::GHOST_TOWN);
    assert_eq!((g.turn().1, g.size(Loc::Hand(P0)), g.actions()), (TurnKind::Outpost, 4, 2));
    g.next_turn();
    g.next_turn();
    assert_eq!((g.turn().0, g.actions()), (P0, 1));

    for (deck, token, hand) in [(5, 0, 6), (0, 0, 5), (8, Tokens::MINUS_CARD, 5)] {
        let mut g = Game::new(&["Ghost Town"]);
        g.arrange(P0, &[id::GHOST_TOWN], &vec![id::COPPER; deck], &[], &[id::ESTATE; 5]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::GHOST_TOWN);
        if deck == 0 {
            // Five Estates in hand and nothing else.
            assert_eq!(g.size(Loc::Deck(P0)) + g.size(Loc::Discard(P0)), 0);
        }
        g.set_tokens(P0, 0, 0, token);
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.tokens(P0).2), (hand, 2, 0), "{deck}");
    }

    let mut g = possessed(&["Ghost Town"], &[id::GHOST_TOWN], &[id::COPPER; 9]);
    g.until(P1, Phase::Night);
    g.play(id::GHOST_TOWN);
    assert_eq!((g.turn().0, g.turn().1, g.size(Loc::Hand(P1)), g.actions()), (P1, TurnKind::Normal, 6, 2));
}

/// Two Buys for one, twice with exactly the coins; not with Debt; no Treasure after it.
#[test]
fn travelling_fair_s_buys() {
    let mut g = game(&["Village"]);
    g.arrange(P0, &[id::SILVER, id::SILVER, id::COPPER], &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.play(id::SILVER);
    g.play(id::SILVER);
    g.until(P0, Phase::Buy);
    g.play(id::TRAVELLING_FAIR);
    assert_eq!((g.coins(), g.buys()), (2, 2));
    g.play(id::TRAVELLING_FAIR);
    assert_eq!((g.coins(), g.buys(), g.legal().contains(&card(id::TRAVELLING_FAIR))), (0, 3, false));
    assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
    let mut debt = game(&["Village"]);
    debt.buy_phase(P0, &[id::GOLD, id::GOLD]);
    debt.set_debt(P0, 1);
    debt.refused(card(id::TRAVELLING_FAIR));
}

/// The question comes for a gain in a Night and in a trash's window: a Market Square's Gold.
#[test]
fn a_gain_inside_the_question_of_another_card() {
    let mut g =
        on(id::TRACKER, 1, &["Watchtower", "Market Square"], &[id::WATCHTOWER, id::MARKET_SQUARE], &[id::COPPER; 6]);
    g.step(card(id::SILVER));
    g.step(card(id::WATCHTOWER));
    g.step(Choice::Mode(0));
    assert_eq!(offered(&g.legal()), [None, Some("Market Square")]);
    g.step(card(id::MARKET_SQUARE));
    assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
    put(&mut g, id::TRACKER, true);
    assert_eq!((quiet(&g), g.count(Loc::Deck(P0), id::GOLD), g.count(Loc::Trash, id::SILVER) > 0), (true, 1, true));
}

/// Sewers' loop of Catacombs and Ducats with an effect that hears every gain: each level keeps a mark
/// for it, whether a card or a landscape made it, and setup's bound counts it.
#[test]
fn the_marks_of_a_landscape_s_effect_in_sewers_loop() {
    let piles = ["Moneylender", "Catacombs", "Ducat", "Village", "Tracker"];
    for (by, piles, lands) in [
        (id::TRACKER, &piles[..], &["Sewers"][..]),
        (id::WAY_OF_THE_SEAL, &piles[..4], &["Sewers", "Way of the Seal"][..]),
        (id::VILLAGE, &piles[..4], &["Sewers"][..]),
    ] {
        let mut g = Game::traits(piles, lands, &[]);
        let bound = crate::setup::Kingdom::from_names(piles, lands).expect("runs").stack_bound();
        g.own(P0, id::SEWERS);
        let maker = if by == id::TRACKER { by } else { id::VILLAGE };
        let hand = [&[maker, id::MONEYLENDER][..], &[id::CATACOMBS; 10], &[id::COPPER; 11]].concat();
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.set_actions(5);
        if by == id::TRACKER {
            g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
        }
        g.play(maker);
        if by == id::WAY_OF_THE_SEAL {
            g.step(card(by));
        }
        g.play(id::MONEYLENDER);
        if g.asks().is_some_and(|a| a.2 == 2) {
            g.step(Choice::Stop);
        }
        g.step(card(id::COPPER));
        let mut levels = 0;
        while !quiet(&g) {
            let legal = g.legal();
            let want = match g.asks().unwrap().1 {
                Asker::Card(id::SEWERS) => card(id::CATACOMBS),
                Asker::Card(id::DUCAT) => card(id::COPPER),
                Asker::Card(id::CATACOMBS) => card(id::DUCAT),
                _ if legal.contains(&card(id::DUCAT)) => card(id::DUCAT),
                _ => card(id::SEWERS),
            };
            levels += u8::from(want == card(id::DUCAT) && g.asks().unwrap().1 == Asker::Card(id::CATACOMBS));
            g.step(if legal.contains(&want) { want } else { legal[0] });
        }
        println!("{by:?}: {levels} levels, {} frames of the bound {bound}", g.max.stack);
        assert_eq!(levels, 10);
        assert!(g.max.stack <= bound, "{by:?}: {} frames over {bound}", g.max.stack);
    }
}

/// Sewers' loop keeps a mark for the effects that hear a gain at each of its levels, so Sewers adds as
/// much to the bound of a kingdom whose one listener is a landscape as to that of one with Collection.
#[test]
fn sewers_loop_counts_the_marks_of_a_landscape_that_listens() {
    let bound = |pile: &str, lands: &[&str]| {
        crate::setup::Kingdom::from_names(&["Catacombs", "Ducat", pile], lands).expect("runs").stack_bound()
    };
    let card = bound("Collection", &["Sewers"]) - bound("Collection", &[]);
    for land in LANDS {
        assert_eq!(bound("Village", &["Sewers", land]) - bound("Village", &[land]), card, "{land}");
    }
}

/// The other player knew the five cards in place: once four are discarded they do not know which one
/// was kept.
#[test]
fn the_one_card_night_watchman_keeps_is_not_told() {
    let five = [id::SILVER, id::GOLD, id::ESTATE, id::CURSE, id::DUCHY];
    for keep in five {
        let mut g = Game::new(&["Night Watchman"]);
        g.arrange(P0, &[id::NIGHT_WATCHMAN; 2], &five, &[id::COPPER; 6], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.show_top(P0, 5);
        assert_eq!(g.known(P1, Loc::Deck(P0)), 5);
        g.play(id::NIGHT_WATCHMAN);
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::NIGHT_WATCHMAN)) {
            let next = g.legal().into_iter().find(|&c| c != Choice::Stop && c != card(keep));
            g.step(next.unwrap_or(Choice::Stop));
        }
        assert_eq!((top(&g, 1), g.size(Loc::Discard(P0))), (vec![keep], 4));
        assert_eq!(g.known(P1, Loc::Deck(P0)), 0, "{keep:?}");
    }
}

/// A Watchtower trashes the last card gained over the window of another, with Tomb to hear it.
#[test]
fn tomb_over_a_watchtower_s_trash_stays_under_the_bound() {
    for lands in [&["Tomb"][..], &["Tomb", "Way of the Seal"], &["Tomb", "Travelling Fair"]] {
        let piles = ["Port", "Watchtower"];
        let bound = crate::setup::Kingdom::from_names(&piles, lands).expect("runs").stack_bound();
        let mut g = Game::traits(&piles, lands, &[]);
        g.arrange(P0, &[id::WATCHTOWER, id::PORT, id::GOLD, id::GOLD, id::GOLD], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(id::PORT);
        if g.legal().contains(&card(id::WAY_OF_THE_SEAL)) {
            g.step(card(id::WAY_OF_THE_SEAL));
        }
        g.until(P0, Phase::Buy);
        g.add_coins(9);
        if lands.contains(&"Travelling Fair") {
            g.play(id::TRAVELLING_FAIR);
        }
        g.play(id::PORT);
        while !quiet(&g) {
            let legal = g.legal();
            let order = [card(id::PORT), card(id::WATCHTOWER)];
            g.step(order.into_iter().find(|c| legal.contains(c)).unwrap_or(legal[0]));
        }
        println!("{lands:?}: {} frames of the bound {bound}, {:?}", g.max.stack, g.vp_tokens());
        assert!(g.max.stack <= bound, "{lands:?}: {} frames over {bound}", g.max.stack);
    }
}
