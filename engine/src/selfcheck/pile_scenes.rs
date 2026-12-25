//! Scenes of the shuffled piles (Knights, Ruins) and their cards beside the cards that read, gain,
//! return, trash or play a card of a pile (docs/rules/cards/dark_ages.md).

use crate::selfcheck::kit::*;
use crate::setup::Kingdom;

const KNIGHTS: [CardId; 10] = [
    id::DAME_ANNA,
    id::DAME_JOSEPHINE,
    id::DAME_MOLLY,
    id::DAME_NATALIE,
    id::DAME_SYLVIA,
    id::SIR_BAILEY,
    id::SIR_DESTRY,
    id::SIR_MARTIN,
    id::SIR_MICHAEL,
    id::SIR_VANDER,
];
const RUINS: [CardId; 5] =
    [id::ABANDONED_MINE, id::RUINED_LIBRARY, id::RUINED_MARKET, id::RUINED_VILLAGE, id::SURVIVORS];
const C: CardId = id::COPPER;
const RETURN: Choice = Choice::Mode(0);

fn game(piles: &[&str], landscapes: &[&str]) -> Game {
    Game::of(Kingdom::from_names(piles, landscapes).expect("a kingdom"), Rules::default(), 17)
}

fn top_of(g: &Game, c: CardId) -> CardId {
    g.s.observe(P0).pile(c)[0]
}

/// Answers for whoever is asked until the Action phase asks P0 again or is over.
fn finish(g: &mut Game) {
    for _ in 0..40 {
        if g.past_actions() || matches!(g.asks(), Some((_, Asker::Turn(_), _))) {
            return;
        }
        let legal = g.legal();
        g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
    }
    panic!("no end");
}

/// P0 has played `knight` from `hand` beside it; P1 holds `held` over `top`.
fn fight(piles: &[&str], knight: CardId, held: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
    let mut g = Game::new(&[&["Dame Anna"], piles].concat());
    g.arrange(P0, &[knight], &[C; 12], &[], &[]);
    g.arrange(P1, held, top, &[], discard);
    g.action_phase();
    g.play(knight);
    g
}

// ---- the piles ----

#[test]
fn the_knights_are_ten_different_cards_and_one_is_up() {
    let g = Game::new(&["Dame Anna"]);
    let o = g.s.observe(P1);
    let up = o.pile(id::DAME_ANNA);
    let (n, of) = o.face_down(id::DAME_ANNA);
    assert_eq!((up.len(), n, of.len()), (1, 9, 9));
    assert!(of.iter().all(|&(c, n)| n == 1 && c != up[0] && KNIGHTS.contains(&c)), "{of:?}");
    assert_eq!(g.s.observe(P0).face_down(id::DAME_ANNA), (n, of));
}

#[test]
fn the_ruins_are_ten_of_fifty_and_come_only_with_a_looter() {
    let g = Game::new(&["Cultist"]);
    let o = g.s.observe(P1);
    let up = o.pile(id::SURVIVORS);
    let (n, of) = o.face_down(id::SURVIVORS);
    assert_eq!((up.len(), n), (1, 9));
    let mut total = 0;
    for r in RUINS {
        let m = of.iter().find(|x| x.0 == r).map_or(0, |x| x.1);
        assert_eq!(m, if r == up[0] { 9 } else { 10 }, "{}", r.name());
        total += m;
    }
    assert_eq!(total, 49);
    assert!(Game::new(&["Dame Anna", "Village"]).s.slot_of(id::SURVIVORS).is_none());
}

/// Only the top card is for sale, at its own price; the next one turns up when it is gone.
#[test]
fn only_the_top_knight_is_bought_and_the_next_turns_up() {
    let mut g = Game::new(&["Dame Anna"]);
    g.show_on_pile(id::SIR_MARTIN);
    g.buy_phase(P0, &[id::GOLD, C]);
    g.set_buys(3);
    g.show_on_pile(id::SIR_MARTIN);
    let legal = g.legal();
    for k in KNIGHTS {
        assert_eq!(legal.contains(&card(k)), k == id::SIR_MARTIN, "{}", k.name());
    }
    let before = g.s.observe(P1).face_down(id::DAME_ANNA).0;
    g.step(card(id::SIR_MARTIN));
    assert_eq!(g.coins(), 0);
    let o = g.s.observe(P1);
    assert_eq!((o.pile(id::DAME_ANNA).len(), o.face_down(id::DAME_ANNA).0), (1, before - 1));
    assert!(o.pile(id::DAME_ANNA)[0] != id::SIR_MARTIN);
}

/// The next Knight is each of those left with the same chance; the next Ruins in proportion to the
/// fifty less those seen.
#[test]
fn the_next_card_has_the_chance_of_a_shuffled_pile() {
    let mut g = Game::new(&["Dame Anna"]);
    g.show_on_pile(id::SIR_MARTIN);
    let mut n = [0u32; 10];
    for seed in 0..9000 {
        let mut h = g;
        h.rng = crate::selfcheck::Capped::test(seed);
        h.to_hand(P0, id::SIR_MARTIN);
        let t = top_of(&h, id::DAME_ANNA);
        n[KNIGHTS.iter().position(|&k| k == t).unwrap()] += 1;
    }
    for (i, &m) in n.iter().enumerate() {
        let want = if KNIGHTS[i] == id::SIR_MARTIN { 0 } else { 1000 };
        assert!((m as i32 - want).abs() < 150, "{}: {m}", KNIGHTS[i].name());
    }

    let mut g = Game::new(&["Cultist"]);
    let first = top_of(&g, id::SURVIVORS);
    for _ in 0..3 {
        g.show_on_pile(top_of(&g, id::SURVIVORS));
        g.to_hand(P0, top_of(&g, id::SURVIVORS));
    }
    let (_, of) = g.s.observe(P0).face_down(id::SURVIVORS);
    let total: u32 = of.iter().map(|x| u32::from(x.1)).sum();
    assert_eq!(total, 46, "four seen, {first:?} the first");
    let up = top_of(&g, id::SURVIVORS);
    let mut n = [0u32; 5];
    for seed in 0..9200 {
        let mut h = g;
        h.rng = crate::selfcheck::Capped::test(seed);
        h.to_hand(P0, up);
        let t = top_of(&h, id::SURVIVORS);
        n[RUINS.iter().position(|&k| k == t).unwrap()] += 1;
    }
    for (i, &m) in n.iter().enumerate() {
        let want = 200 * of.iter().find(|x| x.0 == RUINS[i]).map_or(0, |x| i32::from(x.1));
        assert!((m as i32 - want).abs() < 200, "{}: {m} against {want}", RUINS[i].name());
    }
}

/// A sampled world gives the next card the same chance, for either viewer.
#[test]
fn a_sampled_world_keeps_the_pile_and_its_chances() {
    let mut g = Game::new(&["Dame Anna", "Cultist"]);
    g.show_on_pile(id::SIR_MARTIN);
    let up = top_of(&g, id::SURVIVORS);
    for viewer in [P0, P1] {
        let o = g.s.observe(viewer);
        let mut n = [0u32; 10];
        for seed in 0..4500 {
            let (mut h, mut rng) = (g, crate::selfcheck::Capped::test(seed));
            h.s = o.determinize(&mut rng);
            h.rng = rng;
            assert_eq!(h.s.observe(viewer).face_down(id::DAME_ANNA), o.face_down(id::DAME_ANNA));
            assert_eq!(h.s.observe(viewer).face_down(id::SURVIVORS), o.face_down(id::SURVIVORS));
            assert_eq!(top_of(&h, id::SURVIVORS), up);
            h.to_hand(P0, id::SIR_MARTIN);
            n[KNIGHTS.iter().position(|&k| k == top_of(&h, id::DAME_ANNA)).unwrap()] += 1;
        }
        for (i, &m) in n.iter().enumerate() {
            let want = if KNIGHTS[i] == id::SIR_MARTIN { 0 } else { 500 };
            assert!((m as i32 - want).abs() < 110, "{}: {m}", KNIGHTS[i].name());
        }
    }
}

/// A Knight put back lies on top in sight of both, over the one that was up; the rest stays down.
#[test]
fn a_knight_that_returns_lies_on_top_face_up() {
    let mut g = game(&["Dame Anna", "Village", "Smithy"], &["Way of the Butterfly"]);
    g.arrange(P0, &[id::SIR_BAILEY, id::DAME_MOLLY], &[C; 6], &[], &[]);
    g.action_phase();
    g.set_actions(2);
    let up = top_of(&g, id::DAME_ANNA);
    let down = g.s.observe(P1).face_down(id::DAME_ANNA);
    for (n, k) in [id::SIR_BAILEY, id::DAME_MOLLY].into_iter().enumerate() {
        g.play(k);
        g.step(card(id::WAY_OF_THE_BUTTERFLY));
        g.step(RETURN);
        // Nothing costs exactly 6 but a Gold.
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), n as u8 + 1);
        for p in [P0, P1] {
            let o = g.s.observe(p);
            assert_eq!((o.pile(id::DAME_ANNA)[0], o.pile(id::DAME_ANNA).len()), (k, n + 2));
            assert_eq!(o.face_down(id::DAME_ANNA), down);
        }
    }
    assert_eq!(*g.s.observe(P1).pile(id::DAME_ANNA).last().unwrap(), up);
    g.to_hand(P1, id::DAME_MOLLY);
    assert_eq!(top_of(&g, id::DAME_ANNA), id::SIR_BAILEY);
    g.to_hand(P1, id::SIR_BAILEY);
    assert_eq!(top_of(&g, id::DAME_ANNA), up, "the card known below, not a new draw");
    assert_eq!(g.s.observe(P1).face_down(id::DAME_ANNA), down);
}

/// The gain of Way of the Butterfly comes after the return: a Sir Martin (4) sent back is no card
/// that costs 5, and covers the Knight that was up.
#[test]
fn a_returned_martin_covers_the_five_that_was_up() {
    for (gone, offered) in [(id::SIR_MARTIN, false), (id::SMITHY, true)] {
        let mut g = game(&["Dame Anna", "Village", "Smithy"], &["Way of the Butterfly"]);
        g.arrange(P0, &[gone], &[C; 6], &[], &[]);
        g.show_on_pile(id::SIR_DESTRY);
        g.action_phase();
        g.play(gone);
        g.step(card(id::WAY_OF_THE_BUTTERFLY));
        g.step(RETURN);
        let gained = g.asks().is_some_and(|a| a.1 == Asker::Card(id::WAY_OF_THE_BUTTERFLY));
        assert_eq!(gained && g.legal().contains(&card(id::SIR_DESTRY)), offered);
        if !gained {
            assert_eq!(g.count(Loc::Discard(P0), id::DUCHY), 1);
        }
    }
}

/// An empty pile that gets a card back is no empty pile any more, and that card is the pile.
#[test]
fn a_ruins_back_on_an_empty_pile() {
    let mut g = game(&["Cultist", "Village"], &["Way of the Horse"]);
    g.arrange(P0, &[id::SURVIVORS], &[C; 6], &[], &[]);
    while !g.s.observe(P0).pile(id::SURVIVORS).is_empty() {
        let t = top_of(&g, id::SURVIVORS);
        g.drain(t, 1);
    }
    assert_eq!(g.s.observe(P1).face_down(id::SURVIVORS).0, 0);
    g.action_phase();
    g.play(id::SURVIVORS);
    g.step(card(id::WAY_OF_THE_HORSE));
    let o = g.s.observe(P1);
    assert_eq!((o.pile(id::RUINED_MARKET), o.face_down(id::RUINED_MARKET).0), (vec![id::SURVIVORS], 0));
    assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 1));
    g.to_hand(P1, id::SURVIVORS);
    assert!(g.s.observe(P1).pile(id::SURVIVORS).is_empty(), "no card out of the fifty turns up");
}

/// An empty Ruins or Knights pile counts for the end and for City's look at the piles.
#[test]
fn an_empty_shuffled_pile_is_an_empty_pile() {
    for (name, first) in [("Dame Anna", id::DAME_ANNA), ("Cultist", id::SURVIVORS)] {
        let mut g = Game::new(&[name, "City"]);
        g.arrange(P0, &[id::CITY], &[C; 6], &[], &[]);
        for n in 0..10 {
            let mut early = g;
            early.action_phase();
            early.play(id::CITY);
            assert_eq!(early.size(Loc::Hand(P0)), 1, "{n} of ten are gone");
            let t = top_of(&g, first);
            g.drain(t, 1);
        }
        assert!(g.s.observe(P0).pile(first).is_empty());
        g.action_phase();
        g.play(id::CITY);
        assert_eq!(g.size(Loc::Hand(P0)), 2, "one empty pile: a card more");
    }
    let mut g = Game::new(&["Dame Anna", "Cultist", "Village"]);
    g.buy_phase(P0, &[id::GOLD]);
    g.drain(id::VILLAGE, 10);
    for first in [id::DAME_ANNA, id::SURVIVORS] {
        for _ in 0..10 {
            let t = top_of(&g, first);
            g.drain(t, 1);
        }
    }
    g.step(Choice::Stop);
    finish_game(&g);
}

fn finish_game(g: &Game) {
    assert!(g.s.observe(P0).result().is_some(), "three piles are empty: {:?}", g.asks());
}

/// A card that trashes from the Supply reaches the top card alone: Josephine is a Victory card
/// there, and another Knight is none.
#[test]
fn salt_the_earth_reaches_josephine_only_on_top() {
    for up in [id::DAME_JOSEPHINE, id::DAME_MOLLY] {
        let mut g = game(&["Dame Anna"], &["Salt the Earth"]);
        g.buy_phase(P0, &[id::GOLD, C]);
        g.show_on_pile(up);
        g.step(card(id::SALT_THE_EARTH));
        assert_eq!(g.legal().contains(&card(id::DAME_JOSEPHINE)), up == id::DAME_JOSEPHINE);
        if up == id::DAME_JOSEPHINE {
            let down = g.s.observe(P0).face_down(id::DAME_ANNA).0;
            g.step(card(id::DAME_JOSEPHINE));
            assert_eq!(g.count(Loc::Trash, id::DAME_JOSEPHINE), 1);
            let o = g.s.observe(P1);
            assert_eq!((o.pile(id::DAME_ANNA).len(), o.face_down(id::DAME_ANNA).0), (1, down - 1));
        }
    }
}

/// Both piles are Action piles; one card comes from each, not the card that turns up next.
#[test]
fn populate_takes_one_card_of_each_shuffled_pile() {
    let mut g = game(&["Dame Anna", "Cultist"], &["Populate"]);
    g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD, C]);
    g.set_buys(2);
    let up = [top_of(&g, id::DAME_ANNA), top_of(&g, id::SURVIVORS)];
    g.step(card(id::POPULATE));
    finish(&mut g);
    assert_eq!(up.map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
    assert_eq!((g.size(Loc::Discard(P0)), g.count(Loc::Discard(P0), id::CULTIST)), (3, 1));
}

/// Swindler gives a card of the same cost: the Knight or the Ruins on top, never one below.
#[test]
fn swindler_offers_the_cards_on_top() {
    for (hit, up, first) in [(id::DUCHY, id::SIR_BAILEY, id::DAME_ANNA), (id::CURSE, id::RUINED_LIBRARY, id::SURVIVORS)]
    {
        let mut g = Game::new(&["Dame Anna", "Cultist", "Swindler"]);
        g.arrange(P0, &[id::SWINDLER], &[C; 6], &[], &[]);
        g.arrange(P1, &[], &[hit, C], &[], &[]);
        g.show_on_pile(up);
        g.action_phase();
        g.play(id::SWINDLER);
        let all = if first == id::DAME_ANNA { &KNIGHTS[..] } else { &RUINS[..] };
        for &c in all {
            assert_eq!(g.legal().contains(&card(c)), c == up, "{}", c.name());
        }
        g.step(card(up));
        assert_eq!(g.count(Loc::Discard(P1), up), 1);
    }
}

/// A copy of a Knight is nowhere; of a Ruins only while it is on top.
#[test]
fn jester_copies_only_what_is_on_top() {
    for (hit, up, copies) in [
        (id::SIR_BAILEY, id::DAME_MOLLY, false),
        (id::RUINED_LIBRARY, id::RUINED_MARKET, false),
        (id::RUINED_LIBRARY, id::RUINED_LIBRARY, true),
    ] {
        let mut g = Game::new(&["Dame Anna", "Cultist", "Jester"]);
        g.arrange(P0, &[id::JESTER], &[C; 6], &[], &[]);
        g.arrange(P1, &[], &[hit, C], &[], &[]);
        g.show_on_pile(up);
        g.action_phase();
        g.play(id::JESTER);
        assert_eq!(g.asks().is_some_and(|a| a.1 == Asker::Card(id::JESTER)), copies, "{}", hit.name());
    }
}

/// The types of the cards count one by one: a Cultist has three, Josephine four, a Ruins two.
#[test]
fn the_types_count_one_by_one() {
    for (c, drawn) in [(id::CULTIST, 6 + 3), (id::DAME_JOSEPHINE, 8), (id::SIR_MARTIN, 6), (id::SURVIVORS, 4)] {
        let mut g = Game::new(&["Dame Anna", "Cultist", "Maroon"]);
        g.arrange(P0, &[id::MAROON, c], &[C; 15], &[], &[]);
        g.action_phase();
        g.play(id::MAROON);
        assert_eq!(g.size(Loc::Hand(P0)), drawn, "{}", c.name());
    }
}

/// Points: Josephine 2, the pile of Knights is no Victory pile; Obelisk counts every Knight or
/// every Ruins; Tower counts the cards of an empty pile that are no Victory cards.
#[test]
fn points_of_the_shuffled_piles() {
    let mut g = Game::new(&["Dame Anna"]);
    g.arrange(P0, &[id::DAME_JOSEPHINE, id::DAME_MOLLY], &[C], &[], &[]);
    g.arrange(P1, &[C], &[C], &[], &[]);
    assert_eq!(g.vp(), [2, 0]);

    let mut seen = [false; 2];
    for seed in 0..40 {
        let k = Kingdom::from_names(&["Dame Anna", "Cultist"], &["Obelisk"]).unwrap();
        let mut g = Game::of(k, Rules::default(), seed);
        let pile = g.s.observe(P1).obelisk().expect("a pile");
        g.arrange(P0, &[id::DAME_JOSEPHINE, id::DAME_MOLLY, id::SIR_VANDER], &[C], &[], &[]);
        g.arrange(P1, &[id::SURVIVORS, id::RUINED_LIBRARY], &[id::SURVIVORS], &[], &[id::CULTIST]);
        let want = if KNIGHTS.contains(&pile) {
            seen[0] = true;
            [6, 0]
        } else if RUINS.contains(&pile) {
            seen[1] = true;
            [0, 6]
        } else {
            assert_eq!(pile, id::CULTIST);
            [0, 2]
        };
        assert_eq!(g.landmark_vp(), want, "{}", pile.name());
    }
    assert_eq!(seen, [true; 2], "either pile can be the one");

    let mut g = game(&["Dame Anna", "Cultist"], &["Tower"]);
    g.arrange(P0, &[id::DAME_JOSEPHINE, id::DAME_MOLLY, id::SIR_VANDER], &[id::SURVIVORS], &[], &[]);
    g.arrange(P1, &[C], &[C], &[], &[]);
    assert_eq!(g.landmark_vp(), [0, 0]);
    while !g.s.observe(P0).pile(id::DAME_ANNA).is_empty() {
        let t = top_of(&g, id::DAME_ANNA);
        g.drain(t, 1);
    }
    assert_eq!(g.landmark_vp(), [2, 0]);
    while !g.s.observe(P0).pile(id::SURVIVORS).is_empty() {
        let t = top_of(&g, id::SURVIVORS);
        g.drain(t, 1);
    }
    assert_eq!(g.landmark_vp(), [3, 0]);
}

/// A Trait lies on the whole pile: every Knight costs one less, on the pile and off it, and a
/// Reckless one follows its instructions twice and goes back on top.
#[test]
fn a_trait_on_the_knights_is_on_each_of_them() {
    let g = Game::traits(&["Dame Anna"], &[], &[("Cheap", "Dame Anna")]);
    for k in KNIGHTS {
        let want = if k == id::SIR_MARTIN { 3 } else { 4 };
        assert_eq!(g.s.cost_of(g.slot(k)).coins, want, "{}", k.name());
    }
    let mut g = Game::traits(&["Dame Anna", "Village"], &[], &[("Reckless", "Dame Anna")]);
    g.arrange(P0, &[id::SIR_BAILEY], &[C; 10], &[], &[]);
    g.arrange(P1, &[C], &[id::SILVER, C, id::DAME_MOLLY, C, id::ESTATE], &[], &[]);
    let up = top_of(&g, id::DAME_ANNA);
    g.action_phase();
    let trash = g.size(Loc::Trash);
    g.play(id::SIR_BAILEY);
    assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 2));
    assert_eq!(g.size(Loc::Trash) - trash, 3, "Silver, the Knight of the second time, and Sir Bailey");
    assert_eq!(g.size(Loc::Discard(P1)), 2);
    let mut g = Game::traits(&["Dame Anna", "Village"], &[], &[("Reckless", "Dame Anna")]);
    g.arrange(P0, &[id::SIR_BAILEY], &[C; 10], &[], &[]);
    g.arrange(P1, &[C], &[C; 5], &[], &[]);
    let old = (g.show_on_pile(id::SIR_DESTRY), id::SIR_DESTRY).1;
    g.action_phase();
    g.play(id::SIR_BAILEY);
    g.next_turn();
    let pile = g.s.observe(P1).pile(id::DAME_ANNA);
    assert_eq!(pile[..2], [id::SIR_BAILEY, old], "{up:?}");
    assert_eq!(g.count(Loc::Discard(P0), id::SIR_BAILEY), 0);
}

/// The Supply's top card is played in place, and stays the top card.
#[test]
fn overlord_and_misfits_play_the_top_card_where_it_lies() {
    let mut g = Game::new(&["Dame Anna", "Cultist", "Overlord", "Band of Misfits", "Village"]);
    g.arrange(P0, &[id::OVERLORD, id::BAND_OF_MISFITS], &[C; 10], &[], &[]);
    g.arrange(P1, &[C], &[id::DAME_SYLVIA, C, C, C], &[], &[]);
    g.show_on_pile(id::SIR_DESTRY);
    g.show_on_pile(id::RUINED_VILLAGE);
    g.action_phase();
    g.set_actions(2);
    let mut misfits = g;
    g.play(id::OVERLORD);
    for k in KNIGHTS {
        assert_eq!(g.legal().contains(&card(k)), k == id::SIR_DESTRY, "{}", k.name());
    }
    for r in RUINS {
        assert_eq!(g.legal().contains(&card(r)), r == id::RUINED_VILLAGE, "{}", r.name());
    }
    g.step(card(id::SIR_DESTRY));
    assert_eq!(g.size(Loc::Hand(P0)), 1 + 2);
    assert_eq!(g.count(Loc::Trash, id::DAME_SYLVIA), 1);
    assert_eq!((g.count(Loc::Trash, id::SIR_DESTRY), g.count(Loc::Trash, id::OVERLORD)), (0, 0));
    assert_eq!((top_of(&g, id::DAME_ANNA), g.count(Loc::InPlay(P0), id::OVERLORD)), (id::SIR_DESTRY, 1));

    misfits.play(id::BAND_OF_MISFITS);
    assert!(!misfits.legal().contains(&card(id::SIR_DESTRY)), "costs as much as Band of Misfits");
    misfits.step(card(id::RUINED_VILLAGE));
    assert_eq!(misfits.actions(), 2);
    assert_eq!(top_of(&misfits, id::SURVIVORS), id::RUINED_VILLAGE);
}

/// Sir Martin on top may be set aside by Inheritance; the next Knight turns up; the Estate that
/// plays him attacks and stays in play whatever Knight the victim loses.
#[test]
fn an_estate_that_plays_martin_stays() {
    let mut g = Game::new(&["Dame Anna", "Village"]);
    g.show_on_pile(id::SIR_MARTIN);
    g.set_heir(P0, id::SIR_MARTIN);
    assert_ne!(top_of(&g, id::DAME_ANNA), id::SIR_MARTIN);
    g.arrange(P0, &[id::ESTATE], &[C; 6], &[], &[]);
    g.arrange(P1, &[C], &[id::DAME_MOLLY, C, C], &[], &[]);
    g.action_phase();
    let trash = g.size(Loc::Trash);
    g.play(id::ESTATE);
    assert_eq!((g.buys(), g.size(Loc::Trash) - trash), (3, 1));
    assert_eq!((g.count(Loc::InPlay(P0), id::ESTATE), g.count(Loc::Trash, id::SIR_MARTIN)), (1, 0));
}

// ---- the Knights ----

/// What each gives before the attack.
#[test]
fn what_each_knight_gives() {
    for (k, hand, actions, buys, coins) in [
        (id::DAME_JOSEPHINE, 0, 0, 1, 0),
        (id::DAME_MOLLY, 0, 2, 1, 0),
        (id::DAME_SYLVIA, 0, 0, 1, 2),
        (id::SIR_BAILEY, 1, 1, 1, 0),
        (id::SIR_DESTRY, 2, 0, 1, 0),
        (id::SIR_MARTIN, 0, 0, 3, 0),
        (id::SIR_MICHAEL, 0, 0, 1, 0),
        (id::SIR_VANDER, 0, 0, 1, 0),
    ] {
        let g = fight(&[], k, &[C], &[C; 4], &[]);
        assert_eq!(
            (g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.coins()),
            (hand, actions, buys, coins),
            "{}",
            k.name()
        );
        assert_eq!((g.size(Loc::Discard(P1)), g.count(Loc::InPlay(P0), k)), (2, 1));
    }
}

/// The victim picks between two in range; one in range goes by itself; the bounds are 3 and 6 in
/// coins alone.
#[test]
fn the_range_is_three_to_six_in_coins_alone() {
    let piles = ["Familiar", "City Quarter", "Moat", "Village", "Artisan", "King's Court"];
    for (c, goes) in [
        (id::MOAT, false),
        (id::VILLAGE, true),
        (id::GOLD, true),
        (id::ARTISAN, true),
        (id::KINGS_COURT, false),
        (id::FAMILIAR, false),
        (id::CITY_QUARTER, false),
        (id::CURSE, false),
    ] {
        let g = fight(&piles, id::DAME_SYLVIA, &[C], &[c, C, C], &[]);
        assert!(g.past_actions(), "{}", c.name());
        assert_eq!(g.count(Loc::Discard(P1), c), u8::from(!goes), "{}", c.name());
        assert_eq!((g.size(Loc::Discard(P1)), g.size(Loc::Aside(P1))), (2 - u16::from(goes), 0));
    }
    let mut g = fight(&piles, id::DAME_SYLVIA, &[C], &[id::VILLAGE, id::GOLD, C], &[]);
    assert_eq!((g.asks().map(|a| a.0), g.legal().len()), (Some(P1), 2));
    let gold = g.count(Loc::Trash, id::GOLD);
    g.step(card(id::GOLD));
    assert_eq!((g.count(Loc::Trash, id::GOLD), g.count(Loc::Discard(P1), id::VILLAGE)), (gold + 1, 1));
}

/// The costs are those of now: under Highway a Silver is out of range and King's Court in it.
#[test]
fn the_range_reads_the_costs_of_now() {
    let mut g = Game::new(&["Dame Anna", "Highway", "King's Court"]);
    g.arrange(P0, &[id::HIGHWAY, id::DAME_SYLVIA], &[C; 6], &[], &[]);
    g.arrange(P1, &[C], &[id::SILVER, id::KINGS_COURT, C], &[], &[]);
    g.action_phase();
    g.play(id::HIGHWAY);
    let silver = g.count(Loc::Trash, id::SILVER);
    g.play(id::DAME_SYLVIA);
    assert!(g.past_actions(), "one card in range");
    assert_eq!((g.count(Loc::Trash, id::KINGS_COURT), g.count(Loc::Trash, id::SILVER)), (1, silver));
}

/// The played Knight goes with a Knight the attack trashes, and stays when the victim gives
/// another card.
#[test]
fn a_knight_takes_the_other_with_it() {
    for (pick, stays) in [(id::DAME_MOLLY, 0), (id::SILVER, 1)] {
        let mut g = fight(&[], id::DAME_SYLVIA, &[C], &[id::DAME_MOLLY, id::SILVER, C], &[]);
        g.step(card(pick));
        assert_eq!(g.count(Loc::InPlay(P0), id::DAME_SYLVIA), stays);
        assert_eq!(g.count(Loc::Trash, id::DAME_SYLVIA), 1 - stays);
        assert_eq!(g.coins(), 2, "what it gave stays");
    }
    // Two Knights are a choice too, and either takes it.
    for pick in [id::DAME_MOLLY, id::SIR_VANDER] {
        let mut g = fight(&[], id::DAME_SYLVIA, &[C], &[id::DAME_MOLLY, id::SIR_VANDER, C], &[]);
        assert_eq!(g.legal().len(), 2);
        g.step(card(pick));
        assert_eq!(g.count(Loc::Trash, id::DAME_SYLVIA), 1);
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), u8::from(pick == id::SIR_VANDER));
    }
}

/// Sir Vander gives a Gold to the one who trashed him, on either side, at any turn; with no Gold
/// left, none.
#[test]
fn vander_leaves_a_gold_to_his_owner() {
    let g = fight(&[], id::SIR_VANDER, &[C], &[id::DAME_MOLLY, C, C], &[]);
    assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD)), [1, 0]);
    assert_eq!(g.count(Loc::Trash, id::SIR_VANDER), 1);
    let g = fight(&[], id::DAME_SYLVIA, &[C], &[id::SIR_VANDER, C, C], &[]);
    assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD)), [0, 1]);
    let mut g = Game::new(&["Dame Anna"]);
    g.arrange(P0, &[id::SIR_VANDER], &[C; 6], &[], &[]);
    g.arrange(P1, &[C], &[id::DAME_MOLLY, C, C], &[], &[]);
    let n = g.count(Loc::Supply, id::GOLD);
    g.drain(id::GOLD, n);
    g.action_phase();
    g.play(id::SIR_VANDER);
    assert_eq!((g.count(Loc::Trash, id::SIR_VANDER), g.size(Loc::Discard(P0))), (1, 0));
}

/// The victim's trash and what it does, then the rest is discarded, then the played Knight goes: a
/// Gold that Watchtower puts on the deck is not taken for the other card shown.
#[test]
fn the_gold_on_the_deck_is_not_the_rest() {
    let mut g = fight(&["Watchtower"], id::DAME_SYLVIA, &[id::WATCHTOWER], &[id::SIR_VANDER, id::ESTATE, C], &[]);
    let mut n = 0;
    while g.asks().is_some_and(|a| a.0 == P1) {
        assert_eq!(g.count(Loc::Discard(P1), id::ESTATE), 0, "the rest is still to be discarded");
        assert_eq!(g.count(Loc::InPlay(P0), id::DAME_SYLVIA), 1, "the Knight goes last");
        let legal = g.legal();
        let c = [card(id::WATCHTOWER), Choice::Mode(1)].into_iter().find(|c| legal.contains(c));
        g.step(c.unwrap_or(legal[0]));
        n += 1;
    }
    assert!(n > 0, "Watchtower asked");
    assert_eq!((g.count(Loc::Discard(P1), id::ESTATE), g.count(Loc::Trash, id::DAME_SYLVIA)), (1, 1));
    let at = [Loc::Deck(P1), Loc::Discard(P1), Loc::Trash].map(|l| g.count(l, id::GOLD));
    assert_eq!(at[1], 0, "{at:?}");
    assert_eq!(g.size(Loc::Deck(P1)), 1 + u16::from(at[0]));
}

/// Two cards short: the discard pile is shuffled for the second; one card in all is shown alone;
/// none, nothing.
#[test]
fn against_a_short_or_an_empty_deck() {
    let g = fight(&[], id::DAME_SYLVIA, &[C], &[id::SILVER], &[id::ESTATE]);
    assert_eq!((g.count(Loc::Discard(P1), id::ESTATE), g.size(Loc::Discard(P1))), (1, 1));
    let g = fight(&[], id::DAME_SYLVIA, &[C], &[], &[id::DAME_MOLLY]);
    assert_eq!((g.count(Loc::Trash, id::DAME_MOLLY), g.count(Loc::Trash, id::DAME_SYLVIA)), (1, 1));
    let g = fight(&[], id::DAME_SYLVIA, &[], &[], &[]);
    assert!(g.past_actions());
    assert_eq!((g.coins(), g.size(Loc::Discard(P1)), g.count(Loc::InPlay(P0), id::DAME_SYLVIA)), (2, 0, 1));
}

/// A second play reveals and trashes again with the Knight already gone; its gifts come twice, its
/// Gold once.
#[test]
fn a_throned_knight_that_is_gone_attacks_again() {
    let mut g = Game::new(&["Dame Anna", "Throne Room"]);
    g.arrange(P0, &[id::THRONE_ROOM, id::SIR_VANDER], &[C; 6], &[], &[]);
    g.arrange(P1, &[C], &[id::DAME_MOLLY, C, id::SIR_DESTRY, C, C], &[], &[]);
    g.action_phase();
    g.play(id::THRONE_ROOM);
    g.step(card(id::SIR_VANDER));
    let gone = [id::DAME_MOLLY, id::SIR_DESTRY, id::SIR_VANDER].map(|c| g.count(Loc::Trash, c));
    assert_eq!((gone, g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Discard(P1))), ([1, 1, 1], 1, 2));
}

/// Royal Carriage plays a Knight again that stayed, and none that went with another.
#[test]
fn the_carriage_waits_for_a_knight_that_stayed() {
    for (hit, stays) in [(id::SILVER, true), (id::DAME_MOLLY, false)] {
        let mut g = Game::new(&["Dame Anna", "Royal Carriage"]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::DAME_SYLVIA], &[C; 6], &[], &[]);
        g.arrange(P1, &[C], &[hit, C, C, C], &[], &[]);
        g.action_phase();
        g.play(id::DAME_SYLVIA);
        assert_eq!(g.legal().contains(&card(id::ROYAL_CARRIAGE)), stays);
    }
}

/// Moat stops the attack and Sir Michael's discard, not what the Knight gives.
#[test]
fn moat_against_knights() {
    for (k, coins) in [(id::DAME_SYLVIA, 2), (id::SIR_MICHAEL, 0)] {
        let mut g = fight(&["Moat"], k, &[id::MOAT, C, C, C, C], &[id::DAME_MOLLY, C, C], &[]);
        assert_eq!(g.asks().map(|a| a.0), Some(P1));
        g.step(card(id::MOAT));
        finish(&mut g);
        assert_eq!((g.coins(), g.size(Loc::Hand(P1)), g.size(Loc::Deck(P1))), (coins, 5, 3));
        assert_eq!(g.count(Loc::InPlay(P0), k), 1);
    }
}

/// Sir Michael: first down to three cards, then the attack, which may find the cards just
/// discarded.
#[test]
fn michael_s_victim_discards_before_the_reveal() {
    let mut g = fight(&[], id::SIR_MICHAEL, &[id::SILVER, id::GOLD, C, C, C], &[], &[]);
    let before = [id::SILVER, id::GOLD].map(|c| g.count(Loc::Trash, c));
    assert_eq!((g.asks().map(|a| a.0), g.size(Loc::Aside(P1))), (Some(P1), 0));
    g.step(card(id::SILVER));
    g.step(card(id::GOLD));
    finish_victim(&mut g, id::GOLD);
    assert_eq!([id::SILVER, id::GOLD].map(|c| g.count(Loc::Trash, c)), [before[0], before[1] + 1]);
    assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::SILVER)), (3, 1));
    for n in 0..4 {
        let g = fight(&[], id::SIR_MICHAEL, &vec![C; n], &[C; 4], &[]);
        assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1))), (n as u16, 2));
    }
}

fn finish_victim(g: &mut Game, pick: CardId) {
    while g.asks().is_some_and(|a| a.0 == P1) {
        let legal = g.legal();
        g.step(if legal.contains(&card(pick)) { card(pick) } else { legal[0] });
    }
}

/// Of the cards Sir Michael makes the victim discard, the attacker knows the number and the top.
#[test]
fn michael_s_discard_shows_its_top_card_alone() {
    let world = |out: CardId, kept: CardId| {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::SIR_MICHAEL], &[C; 6], &[], &[]);
        g.arrange(P1, &[out, out, kept, kept, id::GOLD], &[C; 6], &[], &[]);
        g.action_phase();
        g.play(id::SIR_MICHAEL);
        g
    };
    let (a, b) = (world(id::ESTATE, id::DUCHY), world(id::DUCHY, id::ESTATE));
    assert!(a.s.observe(P0) == b.s.observe(P0));
    let mut a = a;
    a.step(card(id::ESTATE));
    assert_eq!(a.known(P0, Loc::Hand(P1)), 0);
    a.step(card(id::DUCHY));
    // Two discarded, then two Coppers shown and discarded over them.
    assert_eq!((a.size(Loc::Discard(P1)), a.known(P0, Loc::Discard(P1))), (4, 3));
}

/// Dame Anna trashes none, one or two cards of the hand, two of them together; a Knight that goes
/// so does not take her.
#[test]
fn anna_trashes_from_the_hand_and_stays() {
    let ready = |hand: &[CardId], top: &[CardId]| {
        let mut g = Game::new(&["Dame Anna", "Cultist"]);
        g.arrange(P0, &[&[id::DAME_ANNA], hand].concat(), &[C; 8], &[], &[]);
        g.arrange(P1, &[C], top, &[], &[]);
        g.action_phase();
        g.play(id::DAME_ANNA);
        g
    };
    let mut g = ready(&[id::DAME_MOLLY, id::ESTATE, C], &[C; 4]);
    assert_eq!(g.size(Loc::Discard(P1)), 0, "her own ability first");
    let trash = g.size(Loc::Trash);
    let mut none = g;
    none.step(Choice::Stop);
    assert_eq!((none.size(Loc::Trash), none.size(Loc::Discard(P1))), (trash, 2));
    let mut one = g;
    one.step(card(id::DAME_MOLLY));
    one.step(Choice::Stop);
    assert_eq!((one.size(Loc::Trash), one.count(Loc::InPlay(P0), id::DAME_ANNA)), (trash + 1, 1));
    g.step(card(id::ESTATE));
    assert_eq!(g.size(Loc::Trash), trash, "both go together");
    g.step(card(id::DAME_MOLLY));
    assert_eq!((g.size(Loc::Trash), g.size(Loc::Hand(P0))), (trash + 2, 1));
    assert_eq!((g.count(Loc::InPlay(P0), id::DAME_ANNA), g.size(Loc::Discard(P1))), (1, 2));

    // Two Cultists: six cards.
    let mut g = ready(&[id::CULTIST, id::CULTIST], &[C; 4]);
    g.step(card(id::CULTIST));
    g.step(card(id::CULTIST));
    finish(&mut g);
    assert_eq!((g.count(Loc::Trash, id::CULTIST), g.size(Loc::Hand(P0))), (2, 6));

    let g = ready(&[], &[id::DAME_MOLLY, C]);
    assert!(g.past_actions(), "no card in hand: nothing asked");
    assert_eq!(g.count(Loc::Trash, id::DAME_ANNA), 1);
}

/// Dame Natalie may gain a card of up to three coins: no Potion, no Debt, a Ruins too, the Knight
/// on top when it costs three now.
#[test]
fn natalie_s_gain() {
    let mut g = Game::new(&["Dame Anna", "Cultist", "Highway", "Village", "Smithy", "Vineyard", "City Quarter"]);
    g.arrange(P0, &[id::HIGHWAY, id::DAME_NATALIE], &[C; 6], &[], &[]);
    g.show_on_pile(id::SIR_MARTIN);
    g.show_on_pile(id::SURVIVORS);
    g.arrange(P1, &[C], &[C; 6], &[], &[]);
    g.action_phase();
    let mut plain = g;
    plain.set_actions(2);
    plain.play(id::DAME_NATALIE);
    let l = plain.legal();
    for (c, yes) in [
        (id::VILLAGE, true),
        (id::SURVIVORS, true),
        (id::SILVER, true),
        (id::CURSE, true),
        (id::SMITHY, false),
        (id::SIR_MARTIN, false),
        (id::VINEYARD, false),
        (id::CITY_QUARTER, false),
    ] {
        assert_eq!(l.contains(&card(c)), yes, "{}", c.name());
    }
    assert!(l.contains(&Choice::Stop));
    assert_eq!(plain.size(Loc::Discard(P1)), 0, "the gain comes before the attack");
    plain.step(Choice::Stop);
    assert_eq!((plain.size(Loc::Discard(P0)), plain.size(Loc::Discard(P1))), (0, 2));

    g.play(id::HIGHWAY);
    g.play(id::DAME_NATALIE);
    g.step(card(id::SIR_MARTIN));
    assert_eq!((g.count(Loc::Discard(P0), id::SIR_MARTIN), g.size(Loc::Discard(P1))), (1, 2));
}

/// A card trashed by Sewers after the attack's own does not take the Knight; nor a Way in place of
/// the play attack.
#[test]
fn sewers_and_a_way() {
    let mut g = game(&["Dame Anna"], &["Sewers"]);
    g.own(P1, id::SEWERS);
    g.arrange(P0, &[id::DAME_SYLVIA], &[C; 6], &[], &[]);
    g.arrange(P1, &[id::DAME_MOLLY, C], &[id::SILVER, C, C], &[], &[]);
    g.action_phase();
    g.play(id::DAME_SYLVIA);
    g.step(card(id::SEWERS));
    g.step(card(id::DAME_MOLLY));
    assert_eq!((g.count(Loc::Trash, id::DAME_MOLLY), g.count(Loc::InPlay(P0), id::DAME_SYLVIA)), (1, 1));

    let mut g = game(&["Dame Anna"], &["Way of the Ox"]);
    g.arrange(P0, &[id::DAME_SYLVIA], &[C; 6], &[], &[]);
    g.arrange(P1, &[C], &[id::DAME_MOLLY, C, C], &[], &[]);
    g.action_phase();
    g.play(id::DAME_SYLVIA);
    g.step(card(id::WAY_OF_THE_OX));
    assert_eq!((g.actions(), g.coins(), g.size(Loc::Deck(P1))), (2, 0, 3));
}

/// In a possessed turn the Knight trashed with another is set aside and comes back; the victim is
/// the possessor and loses his card.
#[test]
fn a_possessed_knight_comes_back() {
    let mut g = possessed(&["Dame Anna"], &[id::SIR_VANDER], &[C; 10]);
    g.arrange(P0, &[C], &[id::DAME_MOLLY, C, C, C], &[], &[]);
    g.action_phase();
    let gold = |g: &Game| [P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD));
    g.play(id::SIR_VANDER);
    assert_eq!((g.count(Loc::Trash, id::DAME_MOLLY), g.count(Loc::InPlay(P1), id::SIR_VANDER)), (1, 0));
    assert_eq!((gold(&g), g.count(Loc::Trash, id::SIR_VANDER)), ([1, 0], 0), "the possessor gets the Gold");
    while g.turn().1 == TurnKind::Possessed {
        g.next_turn();
    }
    assert_eq!(g.count(Loc::Discard(P1), id::SIR_VANDER), 1);
}

// ---- Cultist ----

fn cultist(hand: &[CardId], top: &[CardId], piles: &[&str]) -> Game {
    let mut g = Game::new(&[&["Cultist"], piles].concat());
    let mut deck = top.to_vec();
    deck.extend([C; 12]);
    g.arrange(P0, hand, &deck, &[], &[]);
    g.arrange(P1, &[C], &[C; 5], &[], &[]);
    g.action_phase();
    g
}

fn ruins_of(g: &Game, p: Player) -> u8 {
    RUINS.iter().map(|&r| g.count(Loc::Discard(p), r)).sum()
}

#[test]
fn cultists_follow_each_other_without_actions() {
    // The second is drawn by the first.
    let mut g = cultist(&[id::CULTIST], &[id::CULTIST, C], &[]);
    let up = top_of(&g, id::SURVIVORS);
    g.play(id::CULTIST);
    assert_eq!((ruins_of(&g, P1), g.count(Loc::Discard(P1), up), g.size(Loc::Hand(P0))), (1, 1, 2));
    assert_eq!(g.legal(), [Choice::Stop, card(id::CULTIST)]);
    let mut no = g;
    no.step(Choice::Stop);
    assert!(no.past_actions());
    g.step(card(id::CULTIST));
    assert_eq!((ruins_of(&g, P1), g.size(Loc::Hand(P0)), g.actions(), g.played(id::CULTIST)), (2, 3, 0, 2));
    assert!(g.past_actions(), "no third");
}

/// The whole chain of the first play ends before the second play of a throned Cultist starts.
#[test]
fn a_throned_cultist_ends_its_chain_first() {
    let mut g = cultist(&[id::THRONE_ROOM, id::CULTIST, id::CULTIST], &[], &["Throne Room"]);
    g.play(id::THRONE_ROOM);
    g.step(card(id::CULTIST));
    assert_eq!((g.size(Loc::Hand(P0)), ruins_of(&g, P1)), (3, 1));
    g.step(card(id::CULTIST));
    assert!(g.past_actions());
    assert_eq!((g.size(Loc::Hand(P0)), ruins_of(&g, P1)), (6, 3));
}

#[test]
fn a_cultist_with_no_ruins_left_and_against_a_moat() {
    let mut g = cultist(&[id::CULTIST, id::CULTIST], &[], &[]);
    while !g.s.observe(P0).pile(id::SURVIVORS).is_empty() {
        let t = top_of(&g, id::SURVIVORS);
        g.drain(t, 1);
    }
    g.play(id::CULTIST);
    assert_eq!((g.size(Loc::Discard(P1)), g.legal().len()), (0, 2));

    let mut g = cultist(&[id::CULTIST, id::CULTIST], &[], &["Moat"]);
    g.arrange(P1, &[id::MOAT], &[C; 5], &[], &[]);
    g.play(id::CULTIST);
    assert_eq!((g.asks().map(|a| a.0), g.size(Loc::Hand(P0))), (Some(P1), 1), "before the draw");
    g.step(card(id::MOAT));
    while g.asks().is_some_and(|a| a.0 == P1) {
        g.step(Choice::Stop);
    }
    assert_eq!((ruins_of(&g, P1), g.size(Loc::Hand(P0))), (0, 3));
    g.step(card(id::CULTIST));
    assert_eq!(g.asks().map(|a| a.0), Some(P1), "a window for each play");
}

/// Trashed by the attack of a Knight it draws three for its owner, from under the cards shown.
#[test]
fn a_cultist_trashed_by_a_knight_draws_for_the_victim() {
    let mut g = fight(
        &["Cultist"],
        id::DAME_SYLVIA,
        &[C],
        &[id::CULTIST, id::DAME_MOLLY, id::GOLD, id::GOLD, id::GOLD, id::SILVER],
        &[],
    );
    g.step(card(id::CULTIST));
    assert_eq!((g.count(Loc::Hand(P1), id::GOLD), g.size(Loc::Hand(P1))), (3, 4));
    assert_eq!((g.count(Loc::Discard(P1), id::DAME_MOLLY), g.count(Loc::InPlay(P0), id::DAME_SYLVIA)), (1, 1));
    // The deck short: only what is already discarded is shuffled, not the other card shown.
    let mut g = fight(&["Cultist"], id::DAME_SYLVIA, &[], &[id::CULTIST, id::DAME_MOLLY], &[]);
    g.step(card(id::CULTIST));
    assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1))), (0, 1));
}

/// The card that a trash of another kind draws from: a Cultist in the hand trashed by Dame Anna in
/// a possessed turn draws for the possessed player.
#[test]
fn a_possessed_cultist() {
    let mut g = possessed(&["Cultist", "Dame Anna"], &[id::DAME_ANNA, id::CULTIST], &[C; 20]);
    g.play(id::DAME_ANNA);
    g.step(card(id::CULTIST));
    g.close(id::DAME_ANNA);
    finish(&mut g);
    assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Trash, id::CULTIST)), (3, 0));

    let mut g = possessed(&["Cultist"], &[id::CULTIST], &[C; 20]);
    let up = top_of(&g, id::SURVIVORS);
    g.play(id::CULTIST);
    assert_eq!((g.count(Loc::Discard(P0), up), ruins_of(&g, P1)), (1, 0), "the other player is the possessor");
}

// ---- the Ruins ----

#[test]
fn what_each_ruins_gives() {
    for (r, hand, actions, buys, coins) in [
        (id::ABANDONED_MINE, 0, 0, 1, 1),
        (id::RUINED_LIBRARY, 1, 0, 1, 0),
        (id::RUINED_MARKET, 0, 0, 2, 0),
        (id::RUINED_VILLAGE, 0, 1, 1, 0),
    ] {
        let mut g = cultist(&[r], &[], &[]);
        g.play(r);
        assert_eq!(
            (g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.coins()),
            (hand, actions, buys, coins),
            "{}",
            r.name()
        );
    }
}

/// Both or neither: one alone cannot be discarded; the order of two put back is the player's.
#[test]
fn survivors_take_both_or_put_both_back() {
    let start = |top: &[CardId], discard: &[CardId]| {
        let mut g = Game::new(&["Cultist"]);
        g.arrange(P0, &[id::SURVIVORS], top, &[], discard);
        g.arrange(P1, &[C], &[C; 5], &[], &[]);
        g.action_phase();
        g.play(id::SURVIVORS);
        g
    };
    let ends = start(&[id::GOLD, id::ESTATE, C], &[]).every_end(Asker::Card(id::SURVIVORS));
    let mut got: Vec<(u16, u16, Option<CardId>)> = ends
        .iter()
        .map(|g| {
            let top = g.s.observe(P0).deck_position(P0, 0).map(|p| format!("{p:?}"));
            let first =
                [id::GOLD, id::ESTATE].into_iter().find(|c| top.as_deref().is_some_and(|t| t.contains(c.name())));
            (g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0)), first)
        })
        .collect();
    got.sort_unstable_by_key(|x| (x.0, x.2.map(|c| c.name())));
    got.dedup();
    eprintln!("{got:?}");
    assert!(got.iter().all(|x| (x.0, x.1) == (0, 3) || (x.0, x.1) == (2, 1)), "{got:?}");
    assert!(ends.iter().all(|g| g.size(Loc::Aside(P0)) == 0));
    // One card in all; one and a shuffle; none.
    let g = start(&[id::GOLD], &[]);
    let sizes: Vec<_> = g
        .every_end(Asker::Card(id::SURVIVORS))
        .iter()
        .map(|g| (g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))))
        .collect();
    assert!(sizes.contains(&(1, 0)) && sizes.contains(&(0, 1)), "{sizes:?}");
    let g = start(&[id::GOLD], &[id::ESTATE, C]);
    assert_eq!((g.size(Loc::Discard(P0)), g.asks().map(|a| a.1)), (0, Some(Asker::Card(id::SURVIVORS))));
    assert!(start(&[], &[]).past_actions());
}

/// The other player learns nothing of the cards looked at nor of their order, and one of two
/// discarded.
#[test]
fn survivors_show_the_other_player_nothing_but_a_top() {
    let build = |g: &mut Game, x: CardId, y: CardId| {
        g.arrange(P0, &[id::SURVIVORS, C], &[x, y, C, C, C, C, C, C], &[], &[]);
        g.action_phase();
        g.play(id::SURVIVORS);
    };
    let [a, b] = worlds(&["Cultist"], id::GOLD, id::SILVER, build);
    assert!(a.s.observe(P1) == b.s.observe(P1));
    // Whatever is chosen and is legal in both leaves P1 where the worlds are alike, save the top of
    // a discard.
    let mut open = vec![(a, b)];
    let mut n = 0;
    while let Some((a, b)) = open.pop() {
        if a.asks().map(|x| x.1) != Some(Asker::Card(id::SURVIVORS)) {
            if a.size(Loc::Discard(P0)) == 0 {
                assert!(a.s.observe(P1) == b.s.observe(P1));
                n += 1;
            } else {
                assert_eq!((a.size(Loc::Discard(P0)), a.known(P1, Loc::Discard(P0))), (2, 1));
            }
            continue;
        }
        assert!(a.s.observe(P1) == b.s.observe(P1));
        for c in a.legal() {
            if b.legal().contains(&c) {
                let (mut x, mut y) = (a, b);
                x.step(c);
                y.step(c);
                open.push((x, y));
            }
        }
    }
    assert!(n > 0);
}

/// Two cards the other player has seen on the deck: once Survivors has put them back, he knows both
/// and not which lies on top, whichever answer it was; and two alike do not show in what is asked.
#[test]
fn survivors_hide_the_order_of_cards_already_known() {
    let start = |top: [CardId; 2]| {
        let mut g = Game::new(&["Cultist"]);
        g.arrange(P0, &[id::SURVIVORS, C], &[top[0], top[1], C, C, C, C, C, C], &[], &[]);
        g.action_phase();
        g
    };
    let mut g = start([id::GOLD, id::ESTATE]);
    g.show_top(P0, 2);
    g.play(id::SURVIVORS);
    let back: Vec<Game> =
        g.every_end(Asker::Card(id::SURVIVORS)).into_iter().filter(|g| g.size(Loc::Discard(P0)) == 0).collect();
    assert_eq!(back.len(), 2, "either order");
    assert!(back[0].s.observe(P0) != back[1].s.observe(P0));
    assert!(back[0].s.observe(P1) == back[1].s.observe(P1), "P1 learns the order");

    let [mut a, mut b] = [[id::GOLD, id::GOLD], [id::GOLD, id::ESTATE]].map(start);
    // What lies on the deck is P0's to know: P1 sees no difference between two decks.
    a.play(id::SURVIVORS);
    b.play(id::SURVIVORS);
    assert_eq!(a.s.decision(), b.s.decision());
    assert_eq!(a.s.observe(P1).deck_position(P0, 0), b.s.observe(P1).deck_position(P0, 0));
}

/// Both Sir Vanders go in one fight: with one Gold left the victim's comes first.
#[test]
fn the_last_gold_goes_to_the_victim_s_vander() {
    let mut g = Game::new(&["Dame Anna", "Market Square"]);
    g.arrange(P0, &[id::DAME_SYLVIA, id::MARKET_SQUARE], &[C; 6], &[], &[]);
    g.arrange(P1, &[C], &[id::SIR_VANDER, C, C], &[], &[]);
    let n = g.count(Loc::Supply, id::GOLD);
    g.drain(id::GOLD, n - 1);
    g.action_phase();
    g.play(id::DAME_SYLVIA);
    // Sir Vander's Gold, the discard, then Dame Sylvia's trash, which the Market Square hears.
    assert_eq!((g.count(Loc::Discard(P1), id::GOLD), g.size(Loc::Discard(P1))), (1, 2));
    assert_eq!((g.asks().map(|a| a.0), g.count(Loc::Trash, id::DAME_SYLVIA)), (Some(P0), 1));
    assert!(g.legal().contains(&card(id::MARKET_SQUARE)));
    g.step(card(id::MARKET_SQUARE));
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P0), id::MARKET_SQUARE)), (0, 1));
}

/// A Tunnel that Sir Michael makes the victim discard reacts before the cards are shown.
#[test]
fn a_tunnel_discarded_to_michael_reacts_before_the_reveal() {
    let mut g = Game::new(&["Dame Anna", "Tunnel"]);
    g.arrange(P0, &[id::SIR_MICHAEL], &[C; 6], &[], &[]);
    g.arrange(P1, &[id::TUNNEL, C, C, C], &[C; 4], &[], &[]);
    g.action_phase();
    g.play(id::SIR_MICHAEL);
    g.step(card(id::TUNNEL));
    assert_eq!((g.asks().map(|a| a.0), g.size(Loc::Deck(P1)), g.size(Loc::Aside(P1))), (Some(P1), 4, 0));
    assert!(g.legal().contains(&card(id::TUNNEL)));
    g.step(card(id::TUNNEL));
    assert_eq!((g.count(Loc::Discard(P1), id::GOLD), g.size(Loc::Deck(P1))), (1, 2));
}

/// Each Action pile is Obelisk's as often as another, the Ruins and the Knights once each.
#[test]
fn obelisk_picks_a_shuffled_pile_once_and_not_once_a_kind() {
    let mut n = [0u32; 4];
    for seed in 0..2000 {
        let k = Kingdom::from_names(&["Dame Anna", "Cultist", "Village"], &["Obelisk"]).unwrap();
        let pile = Game::of(k, Rules::default(), seed).s.observe(P0).obelisk().expect("a pile");
        let i = match pile {
            c if KNIGHTS.contains(&c) => 0,
            c if RUINS.contains(&c) => 1,
            id::CULTIST => 2,
            _ => 3,
        };
        n[i] += 1;
    }
    assert!(n.iter().all(|&m| (400..600).contains(&m)), "{n:?}");
}

/// The public log names the card turned up, to both players alike, and nothing of those below.
#[test]
fn the_log_tells_both_players_the_card_turned_up() {
    use crate::view::Entry;
    let mut g = Game::new(&["Dame Anna", "Cultist"]);
    g.buy_phase(P0, &[id::GOLD, id::GOLD]);
    let up = top_of(&g, id::DAME_ANNA);
    let logs = [P0, P1].map(|p| g.log_of_choice(card(up), p));
    g.step(card(up));
    let next = top_of(&g, id::DAME_ANNA);
    for log in logs {
        let turned: Vec<_> = log.iter().filter(|e| matches!(e, Entry::TurnedUp { .. })).collect();
        assert_eq!(turned, [&Entry::TurnedUp { card: next }]);
    }
}

/// The Supply holds ten Ruins, not the fifty they are dealt from: its size is the sum of its piles.
#[test]
fn the_size_of_the_supply_is_that_of_its_piles() {
    use crate::observe::Zone;
    let size = |piles: &[&str]| Game::new(piles).s.observe(P0).size(Zone::Supply);
    assert_eq!(size(&["Dame Anna", "Village"]), size(&["Smithy", "Village"]));
    assert_eq!(size(&["Cultist", "Village"]), size(&["Smithy", "Village"]) + 10);
}

/// Sir Michael's victim discards two cards from the hand, one of them on top, and then two shown
/// from the deck. When the card seen on top and one of those shown change places, the cards lie the
/// same in the end: the state is one, so the observation is one, and it is the log that tells the
/// attacker which card came from where. Two worlds of `obscheck` may meet here.
#[test]
fn which_discard_came_from_the_hand_is_in_the_log_alone() {
    let world = |held: CardId, shown: CardId| {
        (0..200)
            .find_map(|seed| {
                let mut g = Game::with(&["Dame Anna"], Rules::default(), 17);
                g.arrange(P0, &[id::SIR_MICHAEL], &[C; 6], &[], &[]);
                g.arrange(P1, &[C, held, C, C, C], &[C, shown, C, C], &[], &[]);
                g.action_phase();
                g.play(id::SIR_MICHAEL);
                g.rng = crate::selfcheck::Capped::test(seed);
                let log = g.logged(card(held));
                let seen = [C, id::ESTATE, id::CURSE].map(|c| g.seen(P0, Loc::Discard(P1), c));
                (seen == [1; 3] && g.top_of_discard(P1) == Some(C)).then_some((g, log))
            })
            .expect("a seed that leaves the held card on top")
    };
    let [(a, log_a), (b, log_b)] = [(id::CURSE, id::ESTATE), (id::ESTATE, id::CURSE)].map(|(x, y)| world(x, y));
    assert_eq!(a.s, b.s);
    assert!(a.s.observe(P0) == b.s.observe(P0));
    assert_ne!(log_a, log_b);
}
