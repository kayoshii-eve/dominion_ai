//! Scenes of what a card out of play takes with it, written from `docs/rules/cards/seaside.md`
//! (場を離れた Duration).

use super::kit::*;
use crate::chance::Rng;

fn ready(piles: &[&str], ways: &[&str], hand: &[CardId]) -> Game {
    let mut g = Game::traits(piles, ways, &[]);
    g.arrange(P0, hand, &[id::COPPER; 40], &[], &[]);
    g.action_phase();
    g
}

/// The kingdom setup refuses: built with another Way, whose place the Horse takes.
fn horse(piles: &[&str], hand: &[CardId]) -> Game {
    let mut g = Game::traits(piles, &["Way of the Ox"], &[]);
    let way = g.s.landscapes.ids.as_mut_slice().iter_mut().find(|w| **w == id::WAY_OF_THE_OX);
    *way.expect("the Way") = id::WAY_OF_THE_HORSE;
    g.arrange(P0, hand, &[id::COPPER; 40], &[], &[]);
    g.action_phase();
    g
}

const HORSE: Choice = Choice::Card(id::WAY_OF_THE_HORSE);

fn all(g: &mut Game, cards: &[CardId]) {
    for &c in cards {
        assert!(g.legal().contains(&card(c)), "{} not among {:?} at {:?}", c.name(), g.legal(), g.asks());
        g.step(card(c));
    }
}

/// Answers a card's questions with the last choice.
fn settle(g: &mut Game) {
    while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_))) {
        g.step(*g.legal().last().expect("a choice"));
    }
}

/// To P0's next turn, past its start.
fn to_mine(g: &mut Game) {
    let from = g.turn().2;
    while g.turn().0 != P0 || g.turn().2 == from {
        g.next_turn();
    }
    while g.s.turn.phase == Phase::Start {
        g.step(g.legal()[0]);
    }
}

fn hand(g: &Game) -> u16 {
    g.size(Loc::Hand(P0))
}

fn mine(g: &Game, c: CardId) -> u8 {
    g.count(Loc::InPlay(P0), c)
}

fn trash(g: &mut Game, p: Player, c: CardId) {
    let k = g.slot(c);
    g.s.zones.select(Loc::InPlay(p), k);
    g.run_steps(&[crate::turn::Step::TrashSelected { from: Loc::InPlay(p) }]);
    assert_eq!(g.count(Loc::InPlay(p), c), 0);
}

/// 1. Two Caravans and two Throne Rooms, one of them trashed, in either order: 5 + 1 + 2.
#[test]
fn of_two_throne_rooms_the_trashed_one_takes_its_own_caravan_s_repeat() {
    for trashed_first in [true, false] {
        let mut g = ready(
            &["Procession", "Throne Room", "Caravan"],
            &[],
            &[id::PROCESSION, id::THRONE_ROOM, id::THRONE_ROOM, id::CARAVAN, id::CARAVAN],
        );
        g.set_actions(3);
        for t in [trashed_first, !trashed_first] {
            if t {
                g.play(id::PROCESSION);
                all(&mut g, &[id::THRONE_ROOM, id::CARAVAN]);
                g.step(Choice::Stop); // The second play of the Throne Room plays nothing.
                settle(&mut g);
                assert_eq!(g.count(Loc::Trash, id::THRONE_ROOM), 1);
            } else {
                g.play(id::THRONE_ROOM);
                all(&mut g, &[id::CARAVAN]);
            }
        }
        to_mine(&mut g);
        assert_eq!((hand(&g), mine(&g, id::CARAVAN), mine(&g, id::THRONE_ROOM)), (8, 2, 1), "{trashed_first}");
    }
}

/// 2. One Caravan repeated by a card that left, the other played once on its own: 5 + 1 + 1.
#[test]
fn a_caravan_not_repeated_loses_nothing() {
    for single_first in [true, false] {
        let mut g = ready(
            &["Procession", "King's Court", "Caravan"],
            &[],
            &[id::PROCESSION, id::KINGS_COURT, id::CARAVAN, id::CARAVAN],
        );
        g.set_actions(3);
        for single in [single_first, !single_first] {
            if single {
                g.play(id::CARAVAN);
            } else {
                g.play(id::PROCESSION);
                all(&mut g, &[id::KINGS_COURT, id::CARAVAN]);
                if g.asks().is_some_and(|a| a.1 == Asker::Card(id::KINGS_COURT)) {
                    g.step(Choice::Stop);
                }
                settle(&mut g);
                assert_eq!(g.count(Loc::Trash, id::KINGS_COURT), 1);
            }
        }
        to_mine(&mut g);
        assert_eq!((hand(&g), mine(&g, id::CARAVAN)), (7, 2), "{single_first}");
        to_mine(&mut g);
        assert_eq!((hand(&g), mine(&g, id::CARAVAN)), (5, 0));
    }
}

/// 3. A Caravan repeated by a Throne Room that is trashed and by a Carriage that stays: 5 + 1 + 1.
#[test]
fn a_duration_repeated_by_two_cards_loses_the_part_of_the_one_that_left() {
    let mut g = Game::new(&["Procession", "Throne Room", "Caravan", "Royal Carriage"]);
    g.to_mat(P0, id::ROYAL_CARRIAGE);
    g.arrange(P0, &[id::PROCESSION, id::THRONE_ROOM, id::CARAVAN], &[id::COPPER; 40], &[], &[]);
    g.action_phase();
    g.play(id::PROCESSION);
    all(&mut g, &[id::THRONE_ROOM, id::CARAVAN]);
    g.call_carriage();
    while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_)) || a.2 != 0) {
        let l = g.legal();
        g.step(if l.contains(&Choice::Stop) { Choice::Stop } else { l[0] });
    }
    assert_eq!((g.count(Loc::Trash, id::THRONE_ROOM), g.played(id::CARAVAN)), (1, 3));
    to_mine(&mut g);
    assert_eq!((hand(&g), mine(&g, id::CARAVAN), mine(&g, id::ROYAL_CARRIAGE)), (7, 1, 1));
}

/// 4. A Carriage that repeated the Throne Room, not the Caravans, is trashed: nothing lost, 5 + 4.
#[test]
fn a_carriage_that_repeated_the_throne_room_takes_nothing() {
    for gone in [None, Some(id::ROYAL_CARRIAGE), Some(id::THRONE_ROOM)] {
        let mut g = Game::new(&["Throne Room", "Caravan", "Royal Carriage"]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::THRONE_ROOM, id::CARAVAN, id::CARAVAN], &[id::COPPER; 40], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        all(&mut g, &[id::CARAVAN]);
        while g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE) == 1 {
            // The windows of the Caravan's two plays are declined; the Throne Room's is taken.
            let of_throne = g.played(id::CARAVAN) == 2 && {
                let mut h = g;
                h.step(card(id::ROYAL_CARRIAGE));
                h.played(id::CARAVAN) == 2
            };
            g.step(if of_throne { card(id::ROYAL_CARRIAGE) } else { Choice::Stop });
        }
        all(&mut g, &[id::CARAVAN]);
        assert_eq!(g.played(id::CARAVAN), 4);
        if let Some(c) = gone {
            trash(&mut g, P0, c);
        }
        to_mine(&mut g);
        assert_eq!(hand(&g), if gone == Some(id::THRONE_ROOM) { 7 } else { 9 }, "{gone:?}");
        assert_eq!(mine(&g, id::ROYAL_CARRIAGE), 0);
    }
}

/// 5. The Duration itself goes back in its third play while the King's Court stays with another one.
#[test]
fn a_duration_that_goes_back_takes_only_its_own() {
    let mut g = horse(&["King's Court", "Caravan"], &[id::KINGS_COURT, id::KINGS_COURT, id::CARAVAN, id::CARAVAN]);
    g.play(id::KINGS_COURT);
    g.step(Choice::Stop);
    all(&mut g, &[id::KINGS_COURT]);
    g.step(Choice::Stop);
    all(&mut g, &[id::CARAVAN]);
    for w in [Choice::Stop, Choice::Stop, HORSE] {
        g.step(w);
    }
    assert_eq!(mine(&g, id::CARAVAN), 0);
    g.step(Choice::Stop); // The inner King's Court again.
    all(&mut g, &[id::CARAVAN]);
    for w in [Choice::Stop; 3] {
        g.step(w);
    }
    assert_eq!(mine(&g, id::CARAVAN), 1);
    to_mine(&mut g);
    assert_eq!((hand(&g), mine(&g, id::CARAVAN), mine(&g, id::KINGS_COURT)), (8, 1, 1));
}

/// 6. A Throne Room goes back to its pile, and a copy taken from there is played on: the old
/// repeats are lost, the new ones stay. 5 + 1 + 2.
#[test]
fn a_throne_room_that_comes_back_into_play_brings_no_old_repeat_back() {
    let mut g = horse(&["Throne Room", "Caravan"], &[id::THRONE_ROOM, id::THRONE_ROOM, id::CARAVAN, id::CARAVAN]);
    g.play(id::THRONE_ROOM);
    g.step(Choice::Stop);
    all(&mut g, &[id::THRONE_ROOM]);
    g.step(Choice::Stop);
    all(&mut g, &[id::CARAVAN]);
    g.step(Choice::Stop);
    g.step(Choice::Stop);
    g.step(HORSE); // The inner one goes back.
    assert_eq!(mine(&g, id::THRONE_ROOM), 1);
    g.to_hand(P0, id::THRONE_ROOM);
    g.set_actions(1);
    g.play(id::THRONE_ROOM);
    g.step(Choice::Stop);
    all(&mut g, &[id::CARAVAN]);
    g.step(Choice::Stop);
    g.step(Choice::Stop);
    assert_eq!(mine(&g, id::THRONE_ROOM), 2);
    to_mine(&mut g);
    assert_eq!((hand(&g), mine(&g, id::CARAVAN), mine(&g, id::THRONE_ROOM)), (8, 2, 1));
}

/// 7. A King's Cache comes back from a Crypt and repeats another Astrolabe: 1, then 3 coins.
#[test]
fn a_king_s_cache_back_from_a_crypt_repeats_anew() {
    let mut g = ready(&["Crypt", "Astrolabe", "King's Cache"], &[], &[id::CRYPT, id::KINGS_CACHE, id::ASTROLABE]);
    g.until(P0, Phase::Treasure);
    g.play(id::KINGS_CACHE);
    g.step(card(id::ASTROLABE));
    g.until(P0, Phase::Night);
    g.play(id::CRYPT);
    g.step(card(id::KINGS_CACHE));
    to_mine(&mut g);
    assert_eq!((g.coins(), g.buys(), g.count(Loc::Hand(P0), id::KINGS_CACHE)), (1, 2, 1));
    g.to_hand(P0, id::ASTROLABE);
    g.until(P0, Phase::Treasure);
    g.play(id::KINGS_CACHE);
    g.step(card(id::ASTROLABE));
    assert_eq!(g.coins(), 4);
    to_mine(&mut g);
    assert_eq!((g.coins(), g.buys(), mine(&g, id::ASTROLABE), mine(&g, id::KINGS_CACHE)), (3, 4, 1, 1));
}

/// 8. The next turn is an extra one: the loss is there already, and the first play is spent in it.
#[test]
fn the_extra_turn_gets_the_first_play_alone() {
    for by in [id::PROCESSION, id::THRONE_ROOM] {
        let mut g = ready(
            &["Procession", "Throne Room", "Caravan", "Outpost"],
            &[],
            &[by, id::THRONE_ROOM, id::CARAVAN, id::OUTPOST],
        );
        g.play(by);
        all(&mut g, &[id::THRONE_ROOM, id::CARAVAN]);
        while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_))) {
            let l = g.legal();
            g.step(if l.contains(&Choice::Stop) { Choice::Stop } else { l[0] });
        }
        g.play(id::OUTPOST);
        g.next_turn();
        while g.s.turn.phase == Phase::Start {
            g.step(g.legal()[0]);
        }
        let repeats = u16::from(by == id::THRONE_ROOM);
        assert_eq!((g.turn().0, hand(&g)), (P0, 4 + repeats), "{}", by.name());
        to_mine(&mut g);
        assert_eq!((hand(&g), g.size(Loc::InPlay(P0))), (5, 0), "{}", by.name());
    }
}

/// 9. The Clean-ups of a possessed turn and of the turn after it take nothing from cards that stay.
#[test]
fn clean_ups_between_take_nothing_from_a_cache_in_play() {
    let mut g =
        ready(&["Possession", "Astrolabe", "King's Cache"], &[], &[id::POSSESSION, id::KINGS_CACHE, id::ASTROLABE]);
    g.play(id::POSSESSION);
    g.until(P0, Phase::Treasure);
    g.play(id::KINGS_CACHE);
    g.step(card(id::ASTROLABE));
    g.next_turn();
    assert_eq!((g.turn().0, g.turn().1), (P1, crate::selfcheck::TurnKind::Possessed));
    to_mine(&mut g);
    assert_eq!((g.coins(), g.buys()), (3, 4));
}

/// 10. In a possessed turn the trashed Throne Room comes back at its end, but not into play.
#[test]
fn in_a_possessed_turn_the_repeat_is_lost_too() {
    let mut g = possessed(
        &["Procession", "Throne Room", "Caravan"],
        &[id::PROCESSION, id::THRONE_ROOM, id::CARAVAN],
        &[id::COPPER; 20],
    );
    g.play(id::PROCESSION);
    all(&mut g, &[id::THRONE_ROOM, id::CARAVAN]);
    g.step(Choice::Stop);
    settle(&mut g);
    assert_eq!(g.count(Loc::InPlay(P1), id::THRONE_ROOM), 0);
    g.next_turn();
    while g.s.turn.phase == Phase::Start {
        g.step(g.legal()[0]);
    }
    assert_eq!((g.turn().0, g.turn().1, g.size(Loc::Hand(P1))), (P1, crate::selfcheck::TurnKind::Normal, 6));
}

/// 11. Until the turn ends the repeats work: a Throne Room trashed in the other player's turn
/// still gives its second Curse for a purchase of that turn, and only one play of coins is left.
#[test]
fn what_is_to_be_lost_works_until_the_other_player_s_turn_ends() {
    let mut g = ready(&["Throne Room", "Swamp Hag"], &[], &[id::THRONE_ROOM, id::SWAMP_HAG]);
    g.play(id::THRONE_ROOM);
    all(&mut g, &[id::SWAMP_HAG]);
    g.next_turn();
    g.until(P1, Phase::Buy);
    trash(&mut g, P0, id::THRONE_ROOM);
    g.set_buys(2); // So that the turn does not end with the purchase.
    g.step(card(id::COPPER));
    assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 2);
    to_mine(&mut g);
    assert_eq!((g.coins(), mine(&g, id::SWAMP_HAG)), (3, 1));
}

/// 12. An Archive keeps the group of its first play for both later turns, whether the Throne Room
/// left in its own turn, in the other player's, or in the owner's next one.
#[test]
fn an_archive_keeps_the_group_of_its_first_play() {
    for when in 0..4 {
        let mut g = ready(&["Throne Room", "Archive"], &[], &[id::THRONE_ROOM, id::ARCHIVE]);
        g.play(id::THRONE_ROOM);
        all(&mut g, &[id::ARCHIVE]);
        settle(&mut g);
        if when == 0 {
            trash(&mut g, P0, id::THRONE_ROOM);
        }
        g.next_turn();
        if when == 1 {
            g.until(P1, Phase::Buy);
            trash(&mut g, P0, id::THRONE_ROOM);
        }
        to_mine(&mut g);
        assert_eq!(hand(&g), if when <= 1 { 6 } else { 7 }, "{when}");
        if when == 2 {
            trash(&mut g, P0, id::THRONE_ROOM);
        }
        to_mine(&mut g);
        assert_eq!((hand(&g), mine(&g, id::ARCHIVE)), (if when <= 2 { 6 } else { 7 }, 1), "{when}");
        assert_eq!(g.size(Loc::Stranded(P0)), [2, 2, 1, 0][when], "{when}");
        to_mine(&mut g);
        assert_eq!((hand(&g), g.size(Loc::InPlay(P0))), (5, 0), "{when}");
    }
}

/// 13. A Tactician whose first play used a Way: the second play's turn start is lost with the
/// Throne Room, and the hand it discarded is not given back.
#[test]
fn a_tactician_s_only_effect_is_lost_with_the_throne_room() {
    for gone in [true, false] {
        let mut g = ready(
            &["Throne Room", "Tactician"],
            &["Way of the Ox"],
            &[id::THRONE_ROOM, id::TACTICIAN, id::COPPER, id::COPPER],
        );
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        all(&mut g, &[id::TACTICIAN]);
        g.step(card(id::WAY_OF_THE_OX));
        g.step(Choice::Stop);
        assert_eq!(hand(&g), 0);
        if gone {
            trash(&mut g, P0, id::THRONE_ROOM);
        }
        to_mine(&mut g);
        assert_eq!((hand(&g), g.buys(), mine(&g, id::TACTICIAN)), if gone { (5, 1, 0) } else { (10, 2, 1) });
    }
}

/// 14. A Specialist played twice: one Caravan played again, one copied. The Specialist trashed:
/// the first loses its repeat, the second had none. 5 + 1 + 1, and 5 + 2 + 1 when it stays.
#[test]
fn a_specialist_s_copy_is_no_repeat() {
    for by in [id::PROCESSION, id::THRONE_ROOM] {
        let mut g = ready(
            &["Procession", "Throne Room", "Specialist", "Caravan"],
            &[],
            &[by, id::SPECIALIST, id::CARAVAN, id::CARAVAN],
        );
        let left = g.count(Loc::Supply, id::CARAVAN);
        g.play(by);
        all(&mut g, &[id::SPECIALIST, id::CARAVAN]);
        let again = g.legal().into_iter().find(|&c| {
            let mut h = g;
            h.step(c);
            h.played(id::CARAVAN) == 2
        });
        g.step(again.expect("again"));
        all(&mut g, &[id::CARAVAN]);
        let copy = g.legal().into_iter().find(|&c| {
            let mut h = g;
            h.step(c);
            h.count(Loc::Supply, id::CARAVAN) < left
        });
        g.step(copy.expect("a copy"));
        settle(&mut g);
        to_mine(&mut g);
        assert_eq!((hand(&g), mine(&g, id::CARAVAN)), (if by == id::PROCESSION { 7 } else { 8 }, 2), "{}", by.name());
    }
}

/// 15. Tiara, King's Cache and Crown each on an Astrolabe, and a Crypt that takes any set of them.
#[test]
fn a_crypt_takes_each_repeater_s_own_part() {
    for taken in 0..8u8 {
        let by = [id::TIARA, id::KINGS_CACHE, id::CROWN];
        let mut g = ready(
            &["Crypt", "Astrolabe", "King's Cache", "Crown", "Tiara"],
            &[],
            &[id::CRYPT, by[0], by[1], by[2], id::ASTROLABE, id::ASTROLABE, id::ASTROLABE],
        );
        g.until(P0, Phase::Treasure);
        for c in by {
            g.play(c);
            g.step(card(id::ASTROLABE));
            while g.asks().is_some_and(|a| !matches!(a.1, Asker::Turn(_))) {
                g.step(Choice::Stop);
            }
        }
        g.until(P0, Phase::Night);
        g.play(id::CRYPT);
        // The Crypt takes several cards in the order it offers them.
        let picks: Vec<Choice> = g.legal();
        for c in picks {
            if (0..3).any(|i| taken >> i & 1 != 0 && c == card(by[i])) {
                g.step(c);
            }
        }
        if g.asks().is_some_and(|a| a.1 == Asker::Card(id::CRYPT)) {
            g.step(Choice::Stop);
        }
        to_mine(&mut g);
        let times: u16 = [2, 3, 2].iter().enumerate().map(|(i, &n)| if taken >> i & 1 != 0 { 1 } else { n }).sum();
        assert_eq!((g.coins(), g.buys()), (times, 1 + times as u8), "{taken:03b}");
    }
}

/// 16. What the owner sees of a loss the other player sees too: the same choices of P1 follow, and
/// no view changes when a card is marked but not yet lost.
#[test]
fn the_views_show_no_mark() {
    let mut g = ready(&["Throne Room", "Caravan"], &[], &[id::THRONE_ROOM, id::CARAVAN]);
    g.play(id::THRONE_ROOM);
    all(&mut g, &[id::CARAVAN]);
    trash(&mut g, P0, id::THRONE_ROOM);
    for p in [P0, P1] {
        let v = g.s.observe(p);
        for _ in 0..5 {
            let s = v.determinize(&mut g.rng);
            assert_eq!(s.observe(p), v);
            let mut h = Game { s, ..g };
            to_mine(&mut h);
            assert_eq!(hand(&h), 6, "a game imagined by {p:?} loses the repeat as well");
        }
    }
}

/// 17. A King's Court on a Haven: the second and third plays set aside `second` and `third`, and
/// are lost with it. The card of the first play alone comes back, the two others stay aside.
#[test]
fn a_haven_repeated_twice_leaves_both_later_cards_aside() {
    let mut wrong = Vec::new();
    for (first, second, third) in [
        (id::DUCHY, id::GOLD, id::SILVER),
        (id::DUCHY, id::GOLD, id::GOLD),
        (id::GOLD, id::GOLD, id::GOLD),
        (id::GOLD, id::DUCHY, id::GOLD),
        (id::GOLD, id::DUCHY, id::DUCHY),
    ] {
        for in_theirs in [false, true] {
            let mut g = ready(&["King's Court", "Haven"], &[], &[id::KINGS_COURT, id::HAVEN, first, second, third]);
            g.play(id::KINGS_COURT);
            all(&mut g, &[id::HAVEN, first, second, third]);
            assert_eq!(g.played(id::HAVEN), 3);
            if in_theirs {
                g.next_turn();
                g.until(P1, Phase::Buy);
            }
            trash(&mut g, P0, id::KINGS_COURT);
            while g.turn().0 == P0 {
                g.next_turn();
            }
            while g.turn().0 == P1 {
                g.next_turn();
            }
            let asked = g.s.turn.phase == Phase::Start && g.legal().len() > 1;
            while g.s.turn.phase == Phase::Start {
                g.step(g.legal()[0]);
            }
            let mut back: Vec<_> = [id::DUCHY, id::GOLD, id::SILVER]
                .iter()
                .flat_map(|&c| vec![c.name(); g.count(Loc::Hand(P0), c).into()])
                .collect();
            back.sort_unstable();
            let left = (g.size(Loc::Stranded(P0)), g.size(Loc::Waiting(crate::zones::Group::haven(P0))));
            if (back.clone(), left, asked) != (vec![first.name()], (2, 0), false) {
                let names = [first, second, third].map(|c| c.name());
                wrong.push(format!(
                    "{names:?} theirs {in_theirs}: back {back:?}, stranded and waiting {left:?}, asked {asked}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The other player sees that a King's Court's Havens hold three cards, and not that two are the same:
/// while they wait, once the King's Court has left play, and once two are left aside for good.
#[test]
fn the_other_player_does_not_see_that_two_havens_hold_the_same_card() {
    let mut worlds = [[id::GOLD, id::SILVER], [id::SILVER, id::GOLD]].map(|[third, left]| {
        let hand = [id::KINGS_COURT, id::HAVEN, id::DUCHY, id::GOLD, third, left];
        let mut g = ready(&["King's Court", "Haven"], &[], &hand);
        g.play(id::KINGS_COURT);
        all(&mut g, &[id::HAVEN, id::DUCHY, id::GOLD, third]);
        g
    });
    let same = |worlds: &[Game; 2], when: &str| {
        assert_eq!(worlds[0].s.observe(P1), worlds[1].s.observe(P1), "{when}");
        for (w, p) in worlds.iter().flat_map(|w| [(w, P0), (w, P1)]) {
            let v = w.s.observe(p);
            assert_eq!(v.determinize(&mut Rng::new(7)).observe(p), v, "{when}, {p:?}");
        }
    };
    same(&worlds, "waiting");
    worlds.iter_mut().for_each(|g| trash(g, P0, id::KINGS_COURT));
    same(&worlds, "marked");
    worlds.iter_mut().for_each(|g| g.next_turn());
    assert!(worlds.iter().all(|g| g.size(Loc::Stranded(P0)) == 2));
    same(&worlds, "stranded");
}

/// A Gear played three times by a King's Court sets three groups aside. The two of the repeats stay
/// aside with the King's Court out of play, equal cards or not, and the first comes back whole.
#[test]
fn a_gear_repeated_twice_leaves_both_later_groups_aside() {
    for groups in [[[id::DUCHY; 2], [id::GOLD; 2], [id::GOLD; 2]], [[id::GOLD; 2]; 3]] {
        let mut cards = vec![id::KINGS_COURT, id::GEAR];
        cards.extend(groups.iter().flatten());
        let mut g = ready(&["King's Court", "Gear"], &[], &cards);
        g.play(id::KINGS_COURT);
        g.step(card(id::GEAR));
        for group in groups {
            all(&mut g, &group);
        }
        assert_eq!((g.played(id::GEAR), hand(&g)), (3, 6));
        trash(&mut g, P0, id::KINGS_COURT);
        to_mine(&mut g);
        assert_eq!((hand(&g), g.size(Loc::Stranded(P0)), mine(&g, id::GEAR)), (7, 4, 1));
        assert_eq!(g.count(Loc::Hand(P0), groups[0][0]), 2);
    }
}

/// A Specialist that Overlord plays in the Supply is not in play, so what the second play of a Haven set
/// aside stays there, and the Haven record allows it.
#[test]
fn the_haven_record_follows_a_specialist_that_is_not_in_play() {
    let mut g = Game::new(&["Overlord", "Specialist", "Haven", "Village"]);
    g.arrange(P0, &[id::OVERLORD, id::HAVEN, id::GOLD, id::GOLD], &[id::COPPER; 9], &[], &[]);
    let gold = card(id::GOLD);
    let script = [card(id::OVERLORD), card(id::SPECIALIST), card(id::HAVEN), gold, Choice::Mode(0), gold];
    let (found, then) = crate::selfcheck::tests::choices_under_the_records(g, &script);
    assert_eq!((found, then.count(Loc::Stranded(P0), id::GOLD)), (None, 1));
}

/// A Crypt that is not in play at the end of a turn gives nothing back: neither the Treasures it took nor,
/// after a first one came back, the rest.
#[test]
fn a_crypt_out_of_play_leaves_what_it_took_aside() {
    for back in [0, 1] {
        let mut g = ready(&["Crypt"], &[], &[id::CRYPT, id::GOLD, id::SILVER]);
        g.until(P0, Phase::Treasure);
        g.play(id::GOLD);
        g.play(id::SILVER);
        g.until(P0, Phase::Night);
        g.play(id::CRYPT);
        // In the order it offers them.
        all(&mut g, &[id::SILVER, id::GOLD]);
        if back == 1 {
            to_mine(&mut g);
        }
        trash(&mut g, P0, id::CRYPT);
        to_mine(&mut g);
        assert_eq!((hand(&g), g.size(Loc::Stranded(P0)), g.size(Loc::InPlay(P0))), (5, 2 - back, 0), "{back}");
    }
}

/// To P0's Buy phase and a purchase of Practice, which plays `card` from the hand twice.
fn practiced(piles: &[&str], hand: &[CardId], c: CardId) -> Game {
    let mut g = ready(piles, &["Practice"], hand);
    g.until(P0, Phase::Buy);
    g.s.turn.coins = 3;
    g.set_buys(2); // So that the turn does not end with the plays.
    g.step(card(id::PRACTICE));
    g.step(card(c));
    g
}

/// An Event is no card that could leave play: both plays of a Duration that Practice plays keep what they
/// set up, and the Duration stays alone (`docs/rules/cards/rising_sun.md`, Practice).
#[test]
fn practice_keeps_both_plays_of_a_duration() {
    let mut g = practiced(&["Caravan"], &[id::CARAVAN], id::CARAVAN);
    assert_eq!(g.played(id::CARAVAN), 2);
    to_mine(&mut g);
    assert_eq!((hand(&g), g.size(Loc::InPlay(P0))), (7, 1));

    let mut g = practiced(&["Haven"], &[id::HAVEN, id::DUCHY, id::DUCHY], id::HAVEN);
    all(&mut g, &[id::DUCHY, id::DUCHY]);
    to_mine(&mut g);
    assert_eq!((g.count(Loc::Hand(P0), id::DUCHY), g.size(Loc::Stranded(P0))), (2, 0));

    let mut g = practiced(&["Gear"], &[id::GEAR, id::ESTATE, id::ESTATE, id::DUCHY, id::DUCHY], id::GEAR);
    all(&mut g, &[id::ESTATE, id::ESTATE, id::DUCHY, id::DUCHY]);
    to_mine(&mut g);
    assert_eq!((hand(&g), g.size(Loc::Stranded(P0))), (9, 0));

    let mut g = practiced(&["Archive"], &[id::ARCHIVE], id::ARCHIVE);
    settle(&mut g);
    for left in [1, 1, 0] {
        to_mine(&mut g);
        assert_eq!((mine(&g, id::ARCHIVE), g.size(Loc::Stranded(P0))), (left, 0));
    }
}

/// Practice plays a Throne Room twice. The Throne Room stays with the two Caravans it repeated, and out of
/// play it takes one play of each.
#[test]
fn a_throne_room_practice_plays_is_a_card_in_play() {
    for gone in [false, true] {
        let mut g =
            practiced(&["Throne Room", "Caravan"], &[id::THRONE_ROOM, id::CARAVAN, id::CARAVAN], id::THRONE_ROOM);
        all(&mut g, &[id::CARAVAN, id::CARAVAN]);
        if gone {
            trash(&mut g, P0, id::THRONE_ROOM);
        }
        to_mine(&mut g);
        assert_eq!((hand(&g), mine(&g, id::CARAVAN)), (if gone { 7 } else { 9 }, 2), "{gone}");
    }
}

/// Coastal Haven keeps cards of the hand in the Clean-up in which a trashed Throne Room's repeat is lost:
/// what Haven's lost play set aside is no card of the hand, and stays aside.
#[test]
fn coastal_haven_keeps_cards_beside_a_loss() {
    let mut g = ready(
        &["Procession", "Throne Room", "Haven", "Underling"],
        &["Coastal Haven"],
        &[id::PROCESSION, id::THRONE_ROOM, id::HAVEN, id::GOLD, id::DUCHY, id::SILVER],
    );
    g.play(id::PROCESSION);
    all(&mut g, &[id::THRONE_ROOM, id::HAVEN, id::GOLD, id::DUCHY]);
    while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_))) {
        g.step(*g.legal().last().expect("a choice"));
    }
    assert_eq!(g.count(Loc::Trash, id::THRONE_ROOM), 1);
    while g.turn().0 == P0 {
        let l = g.legal();
        let keeps = [card(id::COASTAL_HAVEN), card(id::SILVER)].into_iter().find(|c| l.contains(c));
        let keeps = keeps.filter(|_| g.asks().is_some_and(|a| !matches!(a.1, Asker::Turn(_)) || a.2 != 0));
        g.step(keeps.unwrap_or(if l.contains(&Choice::Stop) { Choice::Stop } else { l[0] }));
    }
    assert_eq!((g.count(Loc::Hand(P0), id::SILVER), hand(&g)), (1, 6));
    assert_eq!((g.count(Loc::Stranded(P0), id::DUCHY), g.size(Loc::Stranded(P0))), (1, 1));
    to_mine(&mut g);
    assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::DUCHY)), (1, 0));
}

/// The Ally that hears each play of a Liaison hears both of a Procession, a Crown and a Specialist.
#[test]
fn circle_of_witches_hears_each_play_of_a_card_played_again() {
    for by in [id::PROCESSION, id::CROWN, id::SPECIALIST] {
        let mut g = ready(&[by.name(), "Underling"], &["Circle of Witches"], &[by, id::UNDERLING]);
        g.s.tokens[0].favors = 6;
        g.play(by);
        let (mut asked, turn) = (0, g.turn().2);
        while g.turn().2 == turn && g.s.turn.phase == Phase::Action {
            let l = g.legal();
            let circle = card(id::CIRCLE_OF_WITCHES);
            asked += usize::from(l.contains(&circle));
            let wanted = [circle, card(id::UNDERLING), Choice::Mode(0)];
            g.step(wanted.into_iter().find(|c| l.contains(c)).unwrap_or(l[0]));
        }
        assert_eq!((asked, curses_of(&g)), (2, 2), "{}", by.name());
    }
}

fn curses_of(g: &Game) -> u8 {
    g.count(Loc::Discard(P1), id::CURSE)
}

/// A Snake Witch goes back to its pile in a play of a Procession or a Crown, and a Moat shown to that play
/// keeps its Curse off, whatever the other play was shown.
#[test]
fn a_moat_shown_to_one_play_of_a_snake_witch_answers_that_play() {
    for by in [id::PROCESSION, id::CROWN] {
        for shown in 0..4u8 {
            let mut g = Game::new(&[by.name(), "Snake Witch", "Moat"]);
            g.arrange(P0, &[by, id::SNAKE_WITCH, id::GOLD], &[id::COPPER; 10], &[], &[]);
            g.arrange(P1, &[id::MOAT, id::ESTATE], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.play(by);
            g.step(card(id::SNAKE_WITCH));
            let (mut attack, mut back) = (0, None);
            while let Some(a) = g.asks().filter(|a| !matches!(a.1, Asker::Turn(Phase::Action | Phase::Buy)) || a.2 != 0)
            {
                let l = g.legal();
                if a.0 == P1 {
                    let shows = shown >> attack & 1 != 0;
                    attack += 1;
                    g.step(if shows { card(id::MOAT) } else { Choice::Stop });
                } else if a.1 == Asker::Card(id::SNAKE_WITCH) && l.contains(&Choice::Mode(0)) {
                    back.get_or_insert(attack - 1);
                    g.step(Choice::Mode(0));
                } else {
                    g.step(*l.last().expect("a choice"));
                }
            }
            let play = back.expect("the hand has no two cards alike");
            assert_eq!(curses_of(&g), u8::from(shown >> play & 1 == 0), "{} {shown:02b}", by.name());
        }
    }
}

/// A Knight a Procession plays is trashed once: by the Knight it trashed, in either play, or else by the
/// Procession. The records tell the two apart and count one card.
#[test]
fn a_knight_under_a_procession_is_trashed_once_and_the_records_agree() {
    let (martin, copper) = (id::SIR_MARTIN, id::COPPER);
    for top in [[copper; 4], [martin, copper, copper, copper], [copper, copper, martin, copper]] {
        let mut g = Game::new(&["Procession", "Dame Anna"]);
        g.arrange(P0, &[id::PROCESSION, id::DAME_MOLLY], &[copper; 10], &[], &[]);
        g.arrange(P1, &[id::ESTATE], &[&top[..], &[copper; 8]].concat(), &[], &[]);
        let script = [card(id::PROCESSION), card(id::DAME_MOLLY)];
        let (found, then) = crate::selfcheck::tests::choices_under_the_records(g, &script);
        let trashed = [id::DAME_MOLLY, martin].map(|c| then.count(Loc::Trash, c));
        assert_eq!((found, trashed), (None, [1, u8::from(top.contains(&martin))]), "{top:?}");
    }
}

/// 18. Games of a few piles dense in cards that repeat and Durations: the self-check agrees. In the first
/// pool a King's Court on a Haven is trashed; in the second a Crypt takes, two turns later, the
/// Crown that repeated an Archive (seed 5173, game 416), where the engine is right and the record is not.
#[test]
fn the_records_agree_where_repeaters_often_leave() {
    use crate::selfcheck::{run, Agent, Config};
    const HAVEN: [&str; 8] =
        ["Procession", "King's Court", "Haven", "Festival", "Village", "Laboratory", "Workshop", "Market"];
    const DENSE: [&str; 14] = [
        "Procession",
        "King's Court",
        "Throne Room",
        "Crown",
        "Specialist",
        "Caravan",
        "Haven",
        "Swamp Hag",
        "Archive",
        "Gear",
        "Astrolabe",
        "Crypt",
        "King's Cache",
        "Royal Carriage",
    ];
    // The cards and landscapes of other expansions that a play again meets.
    const MET: [&str; 18] = [
        "Procession",
        "Throne Room",
        "Crown",
        "Specialist",
        "Caravan",
        "Haven",
        "Gear",
        "Archive",
        "Cultist",
        "Dame Anna",
        "Snake Witch",
        "Capital City",
        "Underling",
        "Priest",
        "Practice",
        "Coastal Haven",
        "Circle of Witches",
        "Trappers' Lodge",
    ];
    let mut failed = Vec::new();
    for (name, pool) in [("Haven", &HAVEN[..]), ("dense", &DENSE[..]), ("met", &MET[..])] {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 450, seed: 5173, agent, turn_cap: 1000, pool });
            if r.failures() > 0 {
                failed.push(format!("{name} {agent:?}: {} {:?}", r.failures(), r.first_failure));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
