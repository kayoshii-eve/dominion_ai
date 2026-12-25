//! Scenes of the Omens and the Prophecies written from the rule documents alone
//! (`docs/rules/cards/rising_sun.md`).

use super::kit::*;
use crate::setup::Kingdom;

const LEADER: CardId = id::GREAT_LEADER;
const GROWTH: CardId = id::GROWTH;
const EMPEROR: CardId = id::KIND_EMPEROR;
const RV: CardId = id::RUSTIC_VILLAGE;
const POET: CardId = id::POET;
const MINUS_CARD: u8 = crate::state::Tokens::MINUS_CARD;

/// P0 at its Action phase with `hand` over `top`, `sun` left on `prophecy`.
fn omen(prophecy: CardId, piles: &[&str], ways: &[&str], sun: u8, hand: &[CardId], top: &[CardId]) -> Game {
    let k = Kingdom::from_names(&[&["Poet", "Rustic Village"], piles].concat(), &[&[prophecy.name()], ways].concat());
    let mut g = Game::of(k.expect("a kingdom"), Rules::default(), 17);
    assert_eq!(g.sun(), 5, "two players start with five");
    g.set_sun(sun);
    g.arrange(P0, hand, top, &[], &[]);
    g.arrange(P1, &[id::COPPER; 2], &[id::COPPER; 12], &[], &[]);
    g.action_phase();
    g
}

/// The same after a Poet of P0 took the last Sun this turn; one Action left.
fn came_true(prophecy: CardId, piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = omen(prophecy, piles, &[], 1, &[POET], &[id::COPPER, id::GOLD, id::COPPER]);
    g.play(POET);
    if by(&g) == Some((P0, Asker::Card(EMPEROR))) {
        g.step(card(POET));
    }
    assert_eq!(g.sun(), 0);
    g.arrange(P0, hand, top, &[], &[]);
    g.set_actions(1);
    g.action_phase();
    g
}

fn by(g: &Game) -> Option<(Player, Asker)> {
    g.asks().map(|a| (a.0, a.1))
}

fn asked(g: &Game, p: Player, c: CardId) {
    assert_eq!(by(g), Some((p, Asker::Card(c))), "offered {:?}", g.legal());
}

fn offers(g: &Game, cards: &[CardId]) {
    let mut want: Vec<Choice> = cards.iter().map(|&c| card(c)).collect();
    let mut got = g.legal();
    want.sort_by_key(|c| format!("{c:?}"));
    got.sort_by_key(|c| format!("{c:?}"));
    assert_eq!(got, want);
}

/// Accepts Rustic Village's offer and discards two of `cards`, in the order the pick takes them.
fn discard(g: &mut Game, cards: &[CardId]) {
    asked(g, P0, RV);
    g.step(Choice::Mode(0));
    let mut left = cards.to_vec();
    while g.asks().is_some_and(|a| a == (P0, Asker::Card(RV), 1)) {
        let at = left.iter().position(|&c| g.legal().contains(&card(c))).expect("one of the cards");
        g.step(card(left.remove(at)));
    }
}

const C: CardId = id::COPPER;
const DECK: [CardId; 6] = [id::COPPER, id::GOLD, id::SILVER, id::DUCHY, id::COPPER, id::COPPER];

#[test]
fn an_omen_takes_one_sun_and_a_prophecy_with_suns_does_nothing() {
    for (p, sun) in [(LEADER, 5), (GROWTH, 3), (EMPEROR, 2)] {
        let mut g = omen(p, &["Workshop"], &[], sun, &[RV, C, id::WORKSHOP], &DECK);
        g.play(RV);
        assert_eq!((g.sun(), g.actions()), (sun - 1, 2));
        asked(&g, P0, RV);
        g.step(Choice::Stop);
        g.play(id::WORKSHOP);
        g.step(card(id::SILVER));
        assert_eq!((g.actions(), g.size(Loc::Discard(P0))), (1, 1), "no more Action and no more gain");
    }
}

#[test]
fn the_suns_left_show_to_both() {
    let a = omen(LEADER, &[], &[], 3, &[POET], &DECK);
    let mut b = a;
    b.set_sun(2);
    for p in [P0, P1] {
        assert!(a.s.observe(p) != b.s.observe(p));
    }
}

#[test]
fn throne_room_takes_a_sun_for_each_play() {
    let mut g = omen(LEADER, &["Throne Room"], &[], 2, &[id::THRONE_ROOM, POET, C], &DECK);
    g.play(id::THRONE_ROOM);
    g.step(card(POET));
    assert_eq!((g.sun(), g.actions()), (0, 4), "two Poets, the second one's, Throne Room's");
    let mut g = omen(LEADER, &["Throne Room"], &[], 5, &[id::THRONE_ROOM, POET, C], &DECK);
    g.play(id::THRONE_ROOM);
    g.step(card(POET));
    assert_eq!((g.sun(), g.actions()), (3, 2));
}

#[test]
fn a_reckless_omen_takes_two_suns_in_one_play() {
    let k = Kingdom::from_names(&["Poet", "Village"], &["Great Leader", "Reckless"]).expect("a kingdom");
    let mut g = Game::of(k.with_trait("Reckless", "Poet").expect("fits"), Rules::default(), 17);
    g.arrange(P0, &[POET, C], &DECK, &[], &[]);
    g.action_phase();
    g.play(POET);
    assert_eq!((g.sun(), g.actions()), (3, 2));
    let mut g = Game::of(
        Kingdom::from_names(&["Poet", "Village"], &["Great Leader", "Reckless"])
            .and_then(|k| k.with_trait("Reckless", "Poet"))
            .expect("fits"),
        Rules::default(),
        17,
    );
    g.set_sun(2);
    g.arrange(P0, &[POET, C], &DECK, &[], &[]);
    g.action_phase();
    g.play(POET);
    assert_eq!((g.sun(), g.actions()), (0, 3), "one play: one Action of the Prophecy");
}

#[test]
fn an_omen_played_in_place_takes_a_sun() {
    for host in [id::BAND_OF_MISFITS, id::OVERLORD] {
        let mut g = omen(LEADER, &["Band of Misfits", "Overlord"], &[], 1, &[host, C], &DECK);
        g.play(host);
        g.step(card(POET));
        assert_eq!((g.sun(), g.actions()), (0, 3), "the Poet's, and one for each of the two plays");
    }
}

#[test]
fn a_way_in_place_of_an_omen_takes_no_sun_and_still_is_a_play() {
    let mut g = omen(LEADER, &["Village"], &["Way of the Ox"], 1, &[POET, C], &DECK);
    g.play(POET);
    g.step(card(id::WAY_OF_THE_OX));
    assert_eq!((g.sun(), g.actions(), g.size(Loc::Hand(P0))), (1, 2, 1), "the Way's two Actions alone");
    let mut g = omen(LEADER, &["Village"], &["Way of the Ox"], 1, &[POET, C], &DECK);
    g.play(POET);
    let own: Vec<Choice> = g.legal().into_iter().filter(|&c| c != card(id::WAY_OF_THE_OX)).collect();
    g.step(own[0]);
    assert_eq!((g.sun(), g.actions()), (0, 2));
    g.arrange(P0, &[id::VILLAGE, C], &DECK, &[], &[]);
    g.set_actions(1);
    g.action_phase();
    g.play(id::VILLAGE);
    g.step(card(id::WAY_OF_THE_OX));
    assert_eq!(g.actions(), 3, "an Action played by a Way is an Action played");
}

#[test]
fn great_leader_after_a_card_that_left_play_and_on_every_throne_room_play() {
    let mut g = came_true(LEADER, &["Island"], &[id::ISLAND, C], &DECK);
    g.play(id::ISLAND);
    if by(&g) == Some((P0, Asker::Card(id::ISLAND))) {
        g.step(card(C));
    }
    assert_eq!((g.count(Loc::InPlay(P0), id::ISLAND), g.actions()), (0, 1), "it lies on its mat");
    let mut g = came_true(LEADER, &["Throne Room", "Smithy"], &[id::THRONE_ROOM, id::SMITHY], &DECK);
    g.play(id::THRONE_ROOM);
    g.step(card(id::SMITHY));
    assert_eq!(g.actions(), 3, "two plays of Smithy and Throne Room's own");
    let mut g = came_true(LEADER, &["Mining Village"], &[id::MINING_VILLAGE, C], &DECK);
    g.play(id::MINING_VILLAGE);
    let yes = g.legal().into_iter().find(|&c| c != Choice::Stop && c != Choice::Mode(0)).unwrap_or(g.legal()[0]);
    g.step(yes);
    assert_eq!(g.actions(), 3);
}

/// The gain comes before the card and the Actions of the Omen; any Action of the Supply, whatever
/// it costs, and no declining.
#[test]
fn kind_emperor_at_the_last_sun_gains_before_the_omen_goes_on() {
    let piles = ["Village", "Artist", "Possession", "Harem", "Gardens", "Nobles"];
    let mut g = omen(EMPEROR, &piles, &[], 1, &[RV, C], &DECK);
    g.play(RV);
    asked(&g, P0, EMPEROR);
    assert_eq!((g.sun(), g.size(Loc::Hand(P0)), g.actions()), (0, 1, 0));
    offers(&g, &[POET, RV, id::VILLAGE, id::ARTIST, id::POSSESSION, id::NOBLES]);
    g.step(card(id::ARTIST));
    assert_eq!((g.count(Loc::Hand(P0), id::ARTIST), g.debt(P0), g.actions()), (1, 0, 2));
    assert_eq!(g.size(Loc::Hand(P0)), 3, "the Copper, the Artist, the draw");
    assert_eq!(g.seen(P1, Loc::Hand(P0), id::ARTIST), 1, "a gain is public");
    discard(&mut g, &[id::ARTIST, C]);
    assert_eq!((g.count(Loc::Discard(P0), id::ARTIST), g.size(Loc::Hand(P0))), (1, 1 + 1));
}

/// A Watchtower that puts the gained card onto the deck: the Omen's own draw takes it.
#[test]
fn the_card_of_the_last_sun_put_onto_the_deck_is_the_omen_s_draw() {
    let mut g = omen(EMPEROR, &["Village", "Watchtower"], &[], 1, &[POET, id::WATCHTOWER], &DECK);
    g.play(POET);
    g.step(card(id::VILLAGE));
    assert!(g.legal().contains(&card(id::WATCHTOWER)));
    let before = g.legal();
    let mut done = 0;
    for c in before {
        let mut h = g;
        h.step(c);
        while by(&h) == Some((P0, Asker::Card(id::WATCHTOWER))) {
            h.step(*h.legal().last().expect("a choice"));
        }
        if h.count(Loc::Trash, id::VILLAGE) == 0 {
            assert_eq!(h.count(Loc::Hand(P0), id::VILLAGE), 1, "kept in hand or drawn from the deck: {c:?}");
            done += 1;
        }
    }
    assert!(done > 0);
}

#[test]
fn kind_emperor_gives_the_last_sun_once_under_throne_room() {
    let mut g = omen(EMPEROR, &["Throne Room"], &[], 1, &[id::THRONE_ROOM, POET], &DECK);
    g.play(id::THRONE_ROOM);
    g.step(card(POET));
    asked(&g, P0, EMPEROR);
    g.step(card(RV));
    assert_ne!(by(&g), Some((P0, Asker::Card(EMPEROR))));
    assert_eq!((g.sun(), g.count(Loc::Hand(P0), RV), g.actions()), (0, 1, 2));
}

/// P1's turn under P0's Possession, with `sun` left (0: the Prophecy came true before).
fn owned(prophecy: CardId, piles: &[&str], sun: u8, hand: &[CardId], top: &[CardId]) -> Game {
    let mut g =
        omen(prophecy, &[&["Possession"], piles].concat(), &[], sun.max(1), &[id::POSSESSION, POET, RV], &[C; 12]);
    g.set_actions(3);
    if sun == 0 {
        g.play(POET);
        if by(&g) == Some((P0, Asker::Card(EMPEROR))) {
            g.step(card(POET));
        }
    }
    g.play(id::POSSESSION);
    g.next_turn();
    assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
    if by(&g).map(|a| a.1) == Some(Asker::Card(EMPEROR)) {
        return g;
    }
    g.arrange(P1, hand, top, &[], &[]);
    g.action_phase();
    g
}

#[test]
fn the_last_sun_in_a_possessed_turn_gives_its_card_to_the_possessor() {
    let mut g = owned(EMPEROR, &["Village"], 1, &[POET, C], &DECK);
    let had = g.count(Loc::Discard(P0), id::VILLAGE);
    g.play(POET);
    asked(&g, P1, EMPEROR);
    assert_eq!(g.actor(), Some(P0));
    g.step(card(id::VILLAGE));
    assert_eq!((g.count(Loc::Hand(P1), id::VILLAGE), g.count(Loc::Discard(P0), id::VILLAGE)), (0, had + 1));
    assert_eq!((g.sun(), g.actions()), (0, 1));
}

#[test]
fn the_start_of_a_possessed_turn_gives_its_card_to_the_possessor() {
    let mut g = owned(EMPEROR, &["Village"], 0, &[], &[]);
    asked(&g, P1, EMPEROR);
    assert_eq!(g.actor(), Some(P0));
    g.step(card(id::VILLAGE));
    assert_eq!((g.count(Loc::Hand(P1), id::VILLAGE), g.count(Loc::Discard(P0), id::VILLAGE)), (0, 1));
    g.next_turn();
    asked(&g, P1, EMPEROR);
    assert_eq!((g.turn().1, g.actor()), (TurnKind::Normal, Some(P1)));
}

#[test]
fn great_leader_in_a_possessed_turn() {
    let mut g = owned(LEADER, &["Smithy"], 0, &[id::SMITHY, C], &DECK);
    g.play(id::SMITHY);
    assert_eq!(g.actions(), 1);
}

#[test]
fn an_extra_turn_takes_suns_and_starts_with_the_emperor() {
    let mut g = came_true(EMPEROR, &["Outpost"], &[id::OUTPOST, C], &[C; 12]);
    g.play(id::OUTPOST);
    g.next_turn();
    assert_eq!((g.turn().0, g.turn().1 == TurnKind::Normal), (P0, false));
    asked(&g, P0, EMPEROR);
    let mut g = omen(LEADER, &["Outpost"], &[], 2, &[id::OUTPOST, C], &[C; 12]);
    g.play(id::OUTPOST);
    g.next_turn();
    g.arrange(P0, &[POET, C], &DECK, &[], &[]);
    g.action_phase();
    g.play(POET);
    assert_eq!(g.sun(), 1);
}

const CHEAP: [CardId; 3] = [id::COPPER, id::CURSE, id::ESTATE];

#[test]
fn growth_gains_a_cheaper_card_and_chains() {
    let piles = ["Workshop", "Moat", "Village", "Smithy", "Artisan"];
    let mut g = came_true(GROWTH, &piles, &[id::WORKSHOP, C], &DECK);
    g.play(id::WORKSHOP);
    g.step(card(id::SILVER));
    asked(&g, P0, GROWTH);
    offers(&g, &[&CHEAP[..], &[id::MOAT]].concat());
    g.step(card(C));
    assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Discard(P0), C)), (1, 1));
    assert!(g.past_actions(), "nothing costs less than a Copper: {:?}", g.asks());

    let mut g = came_true(GROWTH, &piles, &[id::GOLD, id::GOLD], &DECK);
    g.buy_phase(P0, &[id::GOLD, id::GOLD]);
    g.step(card(id::GOLD));
    asked(&g, P0, GROWTH);
    offers(
        &g,
        &[&CHEAP[..], &[id::SILVER, id::DUCHY, id::MOAT, id::VILLAGE, id::SMITHY, id::WORKSHOP, POET, RV]].concat(),
    );
    g.step(card(id::SILVER));
    asked(&g, P0, GROWTH);
    offers(&g, &[&CHEAP[..], &[id::MOAT]].concat());
    g.step(card(id::ESTATE));
    assert_ne!(by(&g).map(|a| a.1), Some(Asker::Card(GROWTH)));
}

#[test]
fn growth_after_a_card_that_is_no_treasure_does_nothing() {
    let mut g = came_true(GROWTH, &["Workshop"], &[id::WORKSHOP, C], &DECK);
    g.play(id::WORKSHOP);
    g.step(card(id::ESTATE));
    assert!(g.past_actions());
    assert_eq!(g.size(Loc::Discard(P0)), 1);
}

#[test]
fn growth_reads_the_reduced_costs() {
    let mut g = came_true(
        GROWTH,
        &["Workshop", "Bridge", "Village"],
        &[id::BRIDGE, id::BRIDGE, id::BRIDGE, id::WORKSHOP],
        &DECK,
    );
    g.set_actions(4);
    for _ in 0..3 {
        g.play(id::BRIDGE);
    }
    g.play(id::WORKSHOP);
    g.step(card(id::SILVER));
    assert_ne!(by(&g).map(|a| a.1), Some(Asker::Card(GROWTH)), "a Silver at 0: nothing is cheaper");
    let mut g = came_true(GROWTH, &["Workshop", "Bridge", "Village"], &[id::BRIDGE, id::WORKSHOP], &DECK);
    g.set_actions(2);
    g.play(id::BRIDGE);
    g.play(id::WORKSHOP);
    g.step(card(id::SILVER));
    offers(&g, &CHEAP);
}

#[test]
fn growth_compares_potion_and_debt() {
    let piles = ["Philosopher's Stone", "Vineyard", "University", "Familiar", "Artist", "Village", "Smithy"];
    let mut g = came_true(GROWTH, &piles, &[C], &DECK);
    let mut h = g;
    let c = g.slot(id::PHILOSOPHERS_STONE);
    let gain =
        |card| crate::turn::Step::Gain { player: P0, card, to: crate::turn::GainTo::Discard, own: true, bought: false };
    g.run_steps(&[gain(c)]);
    asked(&g, P0, GROWTH);
    offers(&g, &[&CHEAP[..], &[id::SILVER, id::VILLAGE, id::VINEYARD, id::UNIVERSITY]].concat());
    let c = h.slot(id::POTION);
    h.run_steps(&[gain(c)]);
    offers(&h, &[&CHEAP[..], &[id::SILVER, id::VILLAGE]].concat());
}

#[test]
fn growth_with_no_cheaper_pile_left_gains_nothing() {
    let mut g = came_true(GROWTH, &["Workshop"], &[id::WORKSHOP], &DECK);
    for c in CHEAP {
        let n = g.count(Loc::Supply, c);
        g.drain(c, n);
    }
    let left = g.size(Loc::Supply);
    g.play(id::WORKSHOP);
    g.step(card(id::SILVER));
    assert_ne!(by(&g).map(|a| a.1), Some(Asker::Card(GROWTH)));
    assert_eq!(g.size(Loc::Supply), left - 1, "the Silver alone");
}

#[test]
fn growth_belongs_to_the_player_who_gained() {
    let mut g = came_true(GROWTH, &["Swindler"], &[id::SWINDLER, C], &DECK);
    g.arrange(P1, &[C], &[id::SILVER, C, C], &[], &[]);
    g.action_phase();
    g.play(id::SWINDLER);
    if by(&g) != Some((P1, Asker::Card(GROWTH))) {
        g.step(card(id::SILVER));
    }
    asked(&g, P1, GROWTH);
    assert_eq!(g.actor(), Some(P1));
    g.step(card(id::ESTATE));
    assert_eq!((g.count(Loc::Discard(P1), id::ESTATE), g.count(Loc::Discard(P1), id::SILVER)), (1, 1));

    let mut g = owned(GROWTH, &["Workshop"], 0, &[id::WORKSHOP, C], &DECK);
    let had = g.count(Loc::Discard(P0), id::ESTATE);
    g.play(id::WORKSHOP);
    g.step(card(id::SILVER));
    asked(&g, P0, GROWTH);
    g.step(card(id::ESTATE));
    assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), had + 1);
    assert_eq!(g.size(Loc::Discard(P1)), 0);
}

#[test]
fn growth_after_mine_goes_to_the_discard_pile_and_after_a_trashed_gain_still_comes() {
    let mut g = came_true(GROWTH, &["Mine"], &[id::MINE, C, C], &DECK);
    g.play(id::MINE);
    g.step(card(C));
    if by(&g) == Some((P0, Asker::Card(id::MINE))) {
        g.step(card(id::SILVER));
    }
    asked(&g, P0, GROWTH);
    g.step(card(C));
    assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.count(Loc::Discard(P0), C)), (1, 1));

    let mut g = came_true(GROWTH, &["Workshop", "Watchtower"], &[id::WORKSHOP, id::WATCHTOWER], &DECK);
    g.play(id::WORKSHOP);
    g.step(card(id::SILVER));
    let l = g.legal();
    assert!(l.contains(&card(id::WATCHTOWER)) && l.contains(&card(GROWTH)), "both hear the gain: {l:?}");
}

/// The rest of the Omen that took the last Sun is under the Prophecy: a Treasure gained by what
/// it discards brings Growth's card, before its draw for the discard.
#[test]
fn a_treasure_gained_by_the_rest_of_the_last_omen_grows() {
    let mut g = omen(GROWTH, &["Tunnel"], &[], 1, &[RV, id::TUNNEL, id::ESTATE], &DECK);
    g.play(RV);
    discard(&mut g, &[id::TUNNEL, id::ESTATE]);
    for _ in 0..3 {
        if by(&g) == Some((P0, Asker::Card(GROWTH))) {
            break;
        }
        let l = g.legal();
        g.step(if l.contains(&card(id::TUNNEL)) { card(id::TUNNEL) } else { l[l.len() - 1] });
    }
    asked(&g, P0, GROWTH);
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Hand(P0), id::GOLD)), (1, 0), "not drawn yet");
    g.step(card(C));
    assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1);
}

#[test]
fn poet_takes_what_costs_up_to_three_now() {
    let piles = ["Smithy", "Highway", "Artist", "Vineyard", "Village"];
    for (top, highway, taken) in [
        (id::VILLAGE, false, true),
        (id::SMITHY, false, false),
        (id::SMITHY, true, true),
        (id::ARTIST, false, false),
        (id::VINEYARD, false, false),
        (id::CURSE, false, true),
        (id::DUCHY, true, false),
    ] {
        let mut g = omen(LEADER, &piles, &[], 5, &[POET, id::HIGHWAY], &[C, top, id::GOLD, id::GOLD]);
        if highway {
            g.set_actions(1);
            g.onto_deck(P0, C);
            g.play(id::HIGHWAY);
        }
        g.play(POET);
        let at = [Loc::Hand(P0), Loc::Deck(P0)].map(|l| g.count(l, top));
        assert_eq!(at, if taken { [1, 0] } else { [0, 1] }, "{}", top.name());
        assert_eq!((g.seen(P1, Loc::Hand(P0), top), g.seen(P1, Loc::Deck(P0), top)), (at[0], at[1]), "revealed");
        assert_eq!((g.actions(), g.sun()), (1, 4));
    }
}

#[test]
fn poet_shuffles_when_it_must_and_reveals_nothing_from_nothing() {
    let mut g = omen(LEADER, &[], &[], 5, &[POET], &[]);
    g.play(POET);
    assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.sun()), (0, 1, 4));
    let mut g = omen(LEADER, &[], &[], 5, &[POET], &[id::GOLD]);
    g.arrange(P0, &[POET], &[id::GOLD], &[], &[id::ESTATE]);
    g.action_phase();
    g.play(POET);
    assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::ESTATE)), (1, 1));
    let mut g = omen(LEADER, &[], &[], 5, &[POET], &DECK);
    g.set_tokens(P0, 0, 0, MINUS_CARD);
    g.play(POET);
    assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), C)), (1, 1), "no draw, then the top card");
}

#[test]
fn rustic_village_discards_two_for_a_card_or_what_there_is_for_nothing() {
    let mut g = omen(LEADER, &[], &[], 5, &[RV, C, id::ESTATE], &DECK);
    g.play(RV);
    assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 2));
    let mut no = g;
    no.step(Choice::Stop);
    assert_eq!((no.size(Loc::Hand(P0)), no.size(Loc::Discard(P0))), (3, 0));
    discard(&mut g, &[id::ESTATE, C]);
    assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.count(Loc::Hand(P0), id::GOLD)), (2, 2, 1));
}
