//! Scenes of the cards that trash, or gain from the trash (pool 76).

use super::kit::*;

const PILES: [&str; 10] = [
    "Feodum",
    "Graverobber",
    "Rogue",
    "Lurker",
    "Mint",
    "Investment",
    "Market Square",
    "Watchtower",
    "Astrolabe",
    "Moat",
];
const EVENTS: [&str; 2] = ["Raid", "Maelstrom"];

fn game(hand: &[CardId]) -> Game {
    let mut g = Game::traits(&PILES, &EVENTS, &[]);
    g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
    g.action_phase();
    g
}

/// Puts a new copy of each of `cards` into the trash.
fn into_trash(g: &mut Game, cards: &[CardId]) {
    for &c in cards {
        g.to_hand(P0, c);
        let card = g.slot(c);
        g.run_steps(&[crate::turn::Step::Trash { player: P0, card, from: Loc::Hand(P0), unheard: None }]);
    }
}

fn names(g: &Game) -> Vec<Option<&'static str>> {
    let mut n = offered(&g.legal());
    n.sort();
    n
}

fn silvers(g: &Game, p: Player) -> u8 {
    g.count(Loc::Discard(p), id::SILVER)
}

#[test]
fn raid_gains_a_silver_for_each_in_play_and_marks_the_other() {
    for n in [0u8, 1, 3] {
        let mut g = game(&[]);
        let hand: Vec<CardId> = vec![id::SILVER; usize::from(n)].into_iter().chain([id::GOLD; 2]).collect();
        g.buy_phase(P0, &hand);
        assert!(g.coins() >= 5);
        let pile = g.count(Loc::Supply, id::SILVER);
        g.step(card(id::RAID));
        let gained = pile - g.count(Loc::Supply, id::SILVER);
        assert_eq!((gained, g.tokens(P1).2, g.tokens(P0).2), (n, crate::state::Tokens::MINUS_CARD, 0));
    }
}

#[test]
fn raid_bought_twice_counts_the_same_silvers_again() {
    let mut g = game(&[id::MARKET_SQUARE]);
    g.arrange(P0, &[id::MARKET_SQUARE, id::SILVER, id::GOLD, id::GOLD, id::GOLD], &[id::COPPER; 6], &[], &[]);
    g.play(id::MARKET_SQUARE);
    g.until(P0, Phase::Treasure);
    g.step(Choice::Mode(0));
    let pile = g.count(Loc::Supply, id::SILVER);
    g.step(card(id::RAID));
    g.step(card(id::RAID));
    assert_eq!(pile - g.count(Loc::Supply, id::SILVER), 2);
}

fn maelstrom(other: &[CardId]) -> Game {
    let mut g = game(&[]);
    g.arrange(P1, other, &[id::COPPER; 6], &[], &[]);
    g.buy_phase(P0, &[id::GOLD, id::GOLD]);
    g.arrange(P0, &[id::ESTATE, id::ESTATE, id::COPPER, id::SILVER], &[id::COPPER; 6], &[], &[]);
    g.add_coins(4);
    g.set_buys(2);
    g.step(card(id::MAELSTROM));
    g
}

#[test]
fn maelstrom_trashes_three_of_the_buyer_then_one_of_a_hand_of_five() {
    for (held, asked) in [(5, true), (4, false)] {
        let other: Vec<CardId> = [id::ESTATE].into_iter().chain(vec![id::COPPER; held - 1]).collect();
        let mut g = maelstrom(&other);
        // The third pick is forced.
        for c in [id::COPPER, id::ESTATE] {
            g.step(card(c));
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::SILVER)), (1, 1));
        assert_eq!(g.asks() == Some((P1, Asker::Card(id::MAELSTROM), 2)), asked, "{held} held");
        if asked {
            g.step(card(id::ESTATE));
            assert_eq!(g.size(Loc::Hand(P1)), 4);
        }
    }
}

#[test]
fn maelstrom_takes_a_hand_of_fewer_than_three() {
    let mut g = game(&[]);
    g.buy_phase(P0, &[id::GOLD, id::GOLD]);
    g.arrange(P0, &[id::ESTATE], &[id::COPPER; 6], &[], &[]);
    g.set_buys(2);
    g.step(card(id::MAELSTROM));
    assert_eq!(g.size(Loc::Hand(P0)), 0);
}

#[test]
fn a_feodum_scores_by_thirds_and_gives_its_trasher_three_silvers() {
    let mut g = game(&[id::FEODUM, id::SILVER, id::SILVER]);
    let before = g.vp()[0];
    g.to_hand(P0, id::SILVER);
    assert_eq!(g.vp()[0], before + 1);
    // Trashed on the other player's turn, by the player who had it.
    let mut g = Game::new(&["Feodum", "Swindler"]);
    g.arrange(P0, &[id::SWINDLER], &[id::COPPER; 6], &[], &[]);
    g.arrange(P1, &[], &[id::FEODUM, id::COPPER], &[], &[]);
    g.action_phase();
    g.play(id::SWINDLER);
    g.close(id::SWINDLER);
    assert_eq!((silvers(&g, P1), silvers(&g, P0)), (3, 0));
}

#[test]
fn graverobber_takes_from_the_trash_onto_the_deck() {
    let mut g = game(&[id::GRAVEROBBER]);
    into_trash(&mut g, &[id::SILVER, id::GOLD, id::ESTATE, id::MARKET_SQUARE, id::PROVINCE]);
    g.play(id::GRAVEROBBER);
    g.step(Choice::Mode(0));
    assert_eq!(names(&g), [Some("Gold"), Some("Market Square"), Some("Silver")]);
    g.step(card(id::GOLD));
    assert_eq!(
        (g.count(Loc::Deck(P0), id::GOLD), g.count(Loc::Trash, id::GOLD), g.seen(P1, Loc::Deck(P0), id::GOLD)),
        (1, 0, 1)
    );
}

#[test]
fn graverobber_trashes_an_action_for_one_up_to_three_dearer() {
    let mut g = game(&[id::GRAVEROBBER, id::MARKET_SQUARE, id::MOAT]);
    g.play(id::GRAVEROBBER);
    g.step(Choice::Mode(1));
    g.step(card(id::MARKET_SQUARE));
    assert!(g.legal().contains(&card(id::GOLD)), "3 + 3");
    assert!(!g.legal().contains(&card(id::PROVINCE)));
    g.step(card(id::GOLD));
    assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
}

#[test]
fn either_half_of_graverobber_may_do_nothing() {
    for mode in [0, 1] {
        let mut g = game(&[id::GRAVEROBBER, id::COPPER]);
        g.play(id::GRAVEROBBER);
        g.step(Choice::Mode(mode));
        assert!(g.past_actions(), "mode {mode}");
        assert_eq!(g.size(Loc::Hand(P0)), 1);
    }
}

#[test]
fn rogue_robs_the_trash_when_a_card_of_three_to_six_lies_there() {
    let mut g = game(&[id::ROGUE]);
    into_trash(&mut g, &[id::SILVER, id::DUCHY]);
    g.arrange(P1, &[], &[id::SILVER, id::SILVER], &[], &[]);
    g.play(id::ROGUE);
    assert_eq!(g.coins(), 2);
    assert_eq!(names(&g), [Some("Duchy"), Some("Silver")]);
    g.step(card(id::DUCHY));
    assert_eq!((g.count(Loc::Discard(P0), id::DUCHY), g.size(Loc::Deck(P1))), (1, 2));
}

#[test]
fn rogue_attacks_when_the_trash_offers_nothing_and_moat_stops_it() {
    for moat in [false, true] {
        let mut g = game(&[id::ROGUE]);
        into_trash(&mut g, &[id::PROVINCE]);
        let hand: &[CardId] = if moat { &[id::MOAT] } else { &[] };
        g.arrange(P1, hand, &[id::SILVER, id::GOLD, id::COPPER], &[], &[]);
        g.play(id::ROGUE);
        if moat {
            g.step(card(id::MOAT));
            assert_eq!((g.size(Loc::Deck(P1)), g.coins()), (3, 2));
            continue;
        }
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::ROGUE), 2)));
        assert_eq!(names(&g), [Some("Gold"), Some("Silver")]);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.count(Loc::Discard(P1), id::SILVER)), (1, 1));
        assert_eq!(g.size(Loc::Deck(P1)), 1);
    }
}

#[test]
fn a_rogue_with_nothing_in_range_to_trash_discards_both() {
    let mut g = game(&[id::ROGUE]);
    g.arrange(P1, &[], &[id::ESTATE, id::COPPER], &[], &[]);
    g.play(id::ROGUE);
    assert!(g.past_actions());
    assert_eq!(g.size(Loc::Discard(P1)), 2);
}

#[test]
fn lurker_trashes_from_the_supply_and_its_market_square_hears_it() {
    let mut g = game(&[id::LURKER, id::MARKET_SQUARE]);
    g.play(id::LURKER);
    g.step(Choice::Mode(0));
    let left = g.count(Loc::Supply, id::ROGUE);
    g.step(card(id::ROGUE));
    assert_eq!((g.count(Loc::Supply, id::ROGUE), g.count(Loc::Trash, id::ROGUE), g.actions()), (left - 1, 1, 1));
    g.step(card(id::MARKET_SQUARE));
    assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
}

#[test]
fn lurker_gains_an_action_from_the_trash_and_either_half_may_be_empty() {
    let mut g = game(&[id::LURKER]);
    into_trash(&mut g, &[id::MOAT, id::SILVER]);
    g.play(id::LURKER);
    g.step(Choice::Mode(1));
    assert!(g.past_actions() || g.count(Loc::Discard(P0), id::MOAT) == 1);
    assert_eq!((g.count(Loc::Discard(P0), id::MOAT), g.count(Loc::Trash, id::SILVER)), (1, 1));
    let mut g = game(&[id::LURKER]);
    g.play(id::LURKER);
    g.step(Choice::Mode(1));
    assert_eq!(g.size(Loc::Discard(P0)), 0);
}

#[test]
fn mint_gains_a_copy_of_the_treasure_it_shows() {
    let mut g = game(&[id::MINT, id::SILVER, id::ESTATE]);
    g.play(id::MINT);
    assert_eq!(offered(&g.legal()), [None, Some("Silver")]);
    g.step(card(id::SILVER));
    assert_eq!((silvers(&g, P0), g.count(Loc::Hand(P0), id::SILVER), g.seen(P1, Loc::Hand(P0), id::SILVER)), (1, 1, 1));
}

#[test]
fn a_gained_mint_trashes_every_treasure_in_play_that_is_no_duration() {
    let mut g = game(&[]);
    g.arrange(P0, &[id::ASTROLABE, id::SILVER, id::SILVER, id::GOLD, id::COPPER], &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.step(Choice::Mode(0));
    if g.asks().is_some_and(|a| a.1 == Asker::Turn(Phase::Treasure)) {
        g.play(id::ASTROLABE);
    }
    g.until(P0, Phase::Buy);
    let coins = g.coins();
    g.set_buys(2);
    g.step(card(id::MINT));
    assert_eq!(g.size(Loc::InPlay(P0)), 1, "the Astrolabe stays");
    assert_eq!((g.count(Loc::InPlay(P0), id::ASTROLABE), g.coins()), (1, coins - 5));
    assert_eq!(g.count(Loc::Trash, id::GOLD), 1);
}

#[test]
fn investment_gives_a_coin_or_a_token_for_each_treasure_name() {
    for trash_this in [false, true] {
        let mut g = game(&[]);
        g.arrange(P0, &[id::INVESTMENT, id::ESTATE, id::SILVER, id::SILVER, id::GOLD], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::INVESTMENT);
        g.step(card(id::ESTATE));
        g.step(Choice::Mode(u8::from(trash_this)));
        let tokens = if trash_this { 2 } else { 0 };
        assert_eq!((g.coins(), g.vp_tokens()[0]), (u16::from(!trash_this), tokens));
        assert_eq!(g.count(Loc::Trash, id::INVESTMENT), u8::from(trash_this));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::GOLD), u8::from(trash_this), "shown only when trashed");
    }
}

/// What the other player sees of the hand differs only once Investment is trashed.
#[test]
fn investment_shows_the_hand_only_when_it_goes() {
    let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
        g.arrange(P0, &[id::INVESTMENT, id::ESTATE, x], &[id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
    });
    alike(P1, pair, 0, |g| match g.asks() {
        Some((_, Asker::Card(id::INVESTMENT), 1)) => Choice::Mode(0),
        Some((_, Asker::Card(id::INVESTMENT), _)) => card(id::ESTATE),
        Some((_, Asker::Turn(Phase::Treasure), _)) if g.count(Loc::Hand(P0), id::INVESTMENT) > 0 => {
            card(id::INVESTMENT)
        }
        _ => Choice::Stop,
    });
}

/// Rogue shows the two cards to both; the card under them stays unknown.
#[test]
fn rogue_shows_nothing_but_the_two_revealed() {
    let pair = worlds(&PILES, id::GOLD, id::ESTATE, |g, x, y| {
        g.arrange(P0, &[id::ROGUE], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[], &[id::SILVER, id::COPPER, x, y], &[], &[]);
        g.action_phase();
    });
    alike(P0, pair, 0, playing(&[id::ROGUE]));
}

/// The cards Maelstrom trashes go to the trash for both to see; the rest of the hand stays hidden.
#[test]
fn maelstrom_shows_only_what_it_trashes() {
    let pair = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
        let mut g = game(&[]);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.arrange(P1, &[x, id::ESTATE, id::COPPER, id::COPPER, id::COPPER], &[y, id::COPPER], &[], &[]);
        g
    });
    alike(P0, pair, 0, |g| match g.asks() {
        Some((_, Asker::Card(id::MAELSTROM), _)) => card(id::ESTATE),
        Some((P0, Asker::Turn(Phase::Buy), _)) if g.size(Loc::Trash) < 8 && g.coins() >= 4 => card(id::MAELSTROM),
        _ => Choice::Stop,
    });
}

#[test]
fn a_possessor_gains_what_graverobber_and_rogue_take() {
    let mut g = possessed(&["Graverobber"], &[id::GRAVEROBBER], &[id::COPPER; 6]);
    into_trash(&mut g, &[id::SILVER]);
    g.play(id::GRAVEROBBER);
    g.step(Choice::Mode(0));
    assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Trash, id::SILVER)), (1, 0));
}

#[test]
fn a_way_in_place_of_a_card_leaves_the_card_s_own_effect_out() {
    let landscapes = ["Raid", "Way of the Sheep"];
    for c in [id::GRAVEROBBER, id::ROGUE, id::LURKER, id::MINT] {
        let mut g = Game::traits(&PILES, &landscapes, &[]);
        g.arrange(P0, &[c, id::GOLD, id::MOAT], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        into_trash(&mut g, &[id::MARKET_SQUARE]);
        g.play(c);
        g.step(card(id::WAY_OF_THE_SHEEP));
        assert!(matches!(g.asks(), Some((_, Asker::Turn(_), _))), "{}", c.name());
        assert_eq!((g.coins(), g.count(Loc::InPlay(P0), c), g.count(Loc::Trash, id::MARKET_SQUARE)), (2, 1, 1));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (2, 0));
        assert_eq!(g.tokens(P1).2, 0);
    }
}

/// Debt is paid at a card's own question; the question stays and the card goes on.
#[test]
fn debt_is_paid_in_the_middle_of_each_card() {
    let cases: [(CardId, &[Choice], CardId); 4] = [
        (id::GRAVEROBBER, &[Choice::Mode(1), card(id::MOAT)], id::MARKET_SQUARE),
        (id::ROGUE, &[], id::MARKET_SQUARE),
        (id::LURKER, &[Choice::Mode(1)], id::MARKET_SQUARE),
        (id::MINT, &[], id::GOLD),
    ];
    for (c, before, gained) in cases {
        let mut g = game(&[c, id::GOLD, id::SILVER, id::MOAT]);
        into_trash(&mut g, &[id::MARKET_SQUARE, id::FEODUM, id::MOAT]);
        g.set_debt(P0, 1);
        g.add_coins(3);
        g.play(c);
        for &x in before {
            g.step(x);
        }
        let mut answers = g.legal();
        assert!(answers.contains(&Choice::PAY_DEBT), "{}: {answers:?}", c.name());
        let (asker, coins) = (g.asks(), g.coins());
        g.step(Choice::PAY_DEBT);
        answers.retain(|&a| a != Choice::PAY_DEBT);
        assert_eq!((g.legal(), g.asks(), g.coins()), (answers, asker, coins - 1), "{}", c.name());
        g.step(card(gained));
        assert_eq!(g.count(Loc::Discard(P0), gained), 1, "{}", c.name());
    }
    let mut g = game(&[id::INVESTMENT, id::ESTATE, id::GOLD]);
    g.set_debt(P0, 1);
    g.add_coins(3);
    g.until(P0, crate::turn::Phase::Treasure);
    g.play(id::INVESTMENT);
    g.step(Choice::PAY_DEBT);
    g.step(card(id::ESTATE));
    g.step(Choice::Mode(0));
    assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::INVESTMENT)), (3, 1));
}

/// The other player sees what leaves the hand or the trash and nothing else: the worlds swap a
/// card of the hand with one of the deck.
#[test]
fn graverobber_and_lurker_show_no_hidden_card() {
    use crate::setup::Kingdom;
    let piles = ["Graverobber", "Lurker", "Moat", "Market Square", "Village", "Feodum"];
    let k = Kingdom::from_names(&piles, &[]).expect("a kingdom");
    let cases: [(CardId, &[Choice]); 3] = [
        (id::GRAVEROBBER, &[Choice::Mode(1), card(id::VILLAGE), card(id::MARKET_SQUARE)]),
        (id::GRAVEROBBER, &[Choice::Mode(0), card(id::MARKET_SQUARE)]),
        (id::LURKER, &[Choice::Mode(1), card(id::MARKET_SQUARE)]),
    ];
    for (c, script) in cases {
        let w = [(id::ESTATE, id::PROVINCE), (id::PROVINCE, id::ESTATE)].map(|(x, y)| {
            let mut g = Game::of(k, crate::state::Rules::default(), 17);
            g.arrange(P0, &[c, id::VILLAGE, id::MOAT, x], &[id::COPPER, y, id::COPPER], &[], &[]);
            g.action_phase();
            into_trash(&mut g, &[id::MARKET_SQUARE, id::FEODUM, id::VILLAGE]);
            g
        });
        unseen(P1, w, &[&[card(c)][..], script].concat());
    }
}

/// The records over the cards with every plain Way that fits and a source of Debt.
#[test]
fn selfcheck_runs_clean_with_the_trash_cards_beside_ways_and_debt() {
    use crate::selfcheck::{run, Agent, Config};
    const POOL: [&str; 13] = [
        "Graverobber",
        "Rogue",
        "Lurker",
        "Mint",
        "Investment",
        "City Quarter",
        "Engineer",
        "Feodum",
        "Way of the Sheep",
        "Way of the Horse",
        "Village",
        "Market",
        "Moat",
    ];
    for agent in [Agent::Uniform, Agent::Greedy] {
        let r = run(&Config { games: 1000, seed: 3107, agent, turn_cap: 400, pool: &POOL });
        assert_eq!(r.failures(), 0, "{r}");
    }
}
