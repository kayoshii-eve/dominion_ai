//! Scenes from the first review of the effects that outlive a turn: Lighthouse, Swamp Hag and
//! Enchantress beside the cards that repeat, replace, possess or add turns. Written from
//! `docs/rules/` before the code was read.
use crate::selfcheck::kit::*;
use crate::setup::Kingdom;

const COPPERS: [CardId; 12] = [id::COPPER; 12];

/// The next turn of `p` (the one in progress counts), at its Action phase with `hand` over
/// `top` and then Coppers.
fn turn(g: &mut Game, p: Player, hand: &[CardId], top: &[CardId]) {
    while g.turn().0 != p {
        g.next_turn();
    }
    let copper = g.slot(id::COPPER);
    while g.count(Loc::Trash, id::COPPER) > 0 {
        g.s.zones.trash_to_supply(copper);
    }
    g.arrange(p, hand, &[top, &COPPERS].concat(), &[], &[]);
    g.action_phase();
}

fn start(piles: &[&str], hand: &[CardId]) -> Game {
    let mut g = Game::new(piles);
    turn(&mut g, P0, hand, &[]);
    g
}

fn traits(piles: &[&str], landscapes: &[&str], on: &[(&str, &str)], hand: &[CardId]) -> Game {
    let mut g = Game::traits(piles, landscapes, on);
    turn(&mut g, P0, hand, &[]);
    g
}

/// `p`'s Buy decision, in the turn in progress or the next of its own, rich.
fn shop(g: &mut Game, p: Player, hand: &[CardId], buys: u8) {
    turn(g, p, hand, &[]);
    g.until(p, Phase::Buy);
    g.set_buys(buys);
    g.add_coins(40);
}

fn curses(g: &Game) -> [u8; 2] {
    [P0, P1].map(|p| [Loc::Discard(p), Loc::Hand(p), Loc::Deck(p)].iter().map(|&at| g.count(at, id::CURSE)).sum())
}

fn hand(g: &Game, p: Player) -> u16 {
    g.size(Loc::Hand(p))
}

/// The player in turn plays a Militia: does it reach the other one, who holds five cards?
fn struck(g: &mut Game) -> bool {
    let victim = g.turn().0.other();
    assert_eq!(hand(g, victim), 5);
    g.play(id::MILITIA);
    if g.asks().is_some_and(|a| a.0 == victim) {
        return true;
    }
    hand(g, victim) == 3
}

fn in_play(g: &Game, p: Player, c: CardId) -> u8 {
    g.count(Loc::InPlay(p), c)
}

/// Answers a window of required effects by its first choice until `p` buys again.
fn settle(g: &mut Game, p: Player) {
    for _ in 0..30 {
        if g.asks() == Some((p, Asker::Turn(Phase::Buy), 0)) {
            return;
        }
        let c = g.legal()[0];
        g.step(c);
    }
    panic!("no Buy decision: {:?}", g.asks());
}

fn buy(g: &mut Game, p: Player, c: CardId) {
    g.step(card(c));
    settle(g, p);
}

mod lighthouse {
    use super::*;

    #[test]
    fn protects_until_its_owner_s_next_turn_and_pays_twice() {
        let mut g = start(&["Lighthouse", "Militia", "Village"], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        assert_eq!((g.actions(), g.coins()), (1, 1));
        turn(&mut g, P1, &[id::VILLAGE, id::MILITIA, id::MILITIA], &[]);
        let held = hand(&g, P0);
        g.play(id::VILLAGE);
        g.play(id::MILITIA);
        g.play(id::MILITIA);
        assert_eq!((g.asks().unwrap().0, hand(&g, P0), g.coins()), (P1, held, 4));
        assert_eq!(in_play(&g, P0, id::LIGHTHOUSE), 1);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.actions()), (P0, 1, 1));
        assert_eq!(in_play(&g, P0, id::LIGHTHOUSE), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::LIGHTHOUSE), 1);
        turn(&mut g, P1, &[id::MILITIA], &[]);
        assert!(struck(&mut g), "the protection is over");
    }

    #[test]
    fn every_attack_of_the_other_player_misses() {
        let attacks = crate::selfcheck::EVERY_CARD.map(|n| CardId::by_name(n).expect("a card"));
        let attacks = attacks.into_iter().filter(|&c| crate::ids::info(c).types.has(crate::ids::Types::ATTACK));
        let mut seen = 0;
        for a in attacks {
            let k = Kingdom::from_names(&["Lighthouse", a.name()], &[]).expect("cards the loop runs");
            let witch = |k: Kingdom| k.with_added("Young Witch", "Moat").expect("a Bane");
            let k = if a == id::YOUNG_WITCH { witch(k) } else { k };
            let mut g = Game::of(k, crate::Rules::default(), 17);
            turn(&mut g, P0, &[id::LIGHTHOUSE], &[]);
            g.play(id::LIGHTHOUSE);
            turn(&mut g, P1, &[a, id::GOLD, id::COPPER, id::DUCHY], &[]);
            g.arrange(P0, &[id::GOLD, id::COPPER, id::ESTATE, id::DUCHY, id::SILVER], &COPPERS, &[], &[id::ESTATE]);
            let zones = |g: &Game| [Loc::Hand(P0), Loc::Deck(P0), Loc::Discard(P0)].map(|at| g.size(at));
            let before = zones(&g);
            let types = crate::ids::info(a).types;
            if types.has(crate::ids::Types::NIGHT) {
                g.until(P1, Phase::Night);
            } else if types.has(crate::ids::Types::TREASURE) {
                g.until(P1, Phase::Treasure);
            }
            seen += 1;
            g.play(a);
            for _ in 0..12 {
                let Some((p, by, _)) = g.asks() else { break };
                if g.turn().0 != P1 {
                    break;
                }
                assert_eq!(p, P1, "{} asks the protected player", a.name());
                if !matches!(by, Asker::Card(_)) {
                    break;
                }
                let c = g.legal()[0];
                g.step(c);
            }
            assert_eq!((zones(&g), curses(&g)[0]), (before, 0), "{}", a.name());
        }
        assert!(seen > 20, "{seen} Attacks");
    }

    #[test]
    fn thrown_twice_it_pays_twice_and_stays_with_the_throne_room() {
        let mut g = start(&["Lighthouse", "Militia", "Throne Room"], &[id::THRONE_ROOM, id::LIGHTHOUSE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::LIGHTHOUSE));
        assert_eq!((g.actions(), g.coins()), (2, 2));
        turn(&mut g, P1, &[id::THRONE_ROOM, id::MILITIA], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MILITIA));
        assert_eq!((g.asks().unwrap().0, g.coins()), (P1, 4), "neither play reaches P0");
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P0, 2));
        assert_eq!([id::LIGHTHOUSE, id::THRONE_ROOM].map(|c| in_play(&g, P0, c)), [1, 1]);
        g.next_turn();
        assert_eq!([id::LIGHTHOUSE, id::THRONE_ROOM].map(|c| in_play(&g, P0, c)), [0, 0]);
    }

    #[test]
    fn an_extra_turn_of_the_owner_ends_it() {
        let mut g = start(&["Lighthouse", "Militia", "Outpost"], &[id::LIGHTHOUSE, id::OUTPOST]);
        g.play(id::LIGHTHOUSE);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, g.coins()), (TurnKind::Outpost, 1));
        g.next_turn();
        assert_eq!(in_play(&g, P0, id::LIGHTHOUSE), 0);
        turn(&mut g, P1, &[id::MILITIA], &[]);
        assert!(struck(&mut g));
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P0, 0), "one coin a play, in the extra turn");
    }

    #[test]
    fn both_of_the_other_player_s_turns_are_covered() {
        let mut g = start(&["Lighthouse", "Militia", "Outpost", "Village"], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        turn(&mut g, P1, &[id::VILLAGE, id::OUTPOST, id::MILITIA], &[]);
        g.play(id::VILLAGE);
        g.play(id::OUTPOST);
        g.play(id::MILITIA);
        assert_eq!(g.asks().unwrap().0, P1);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Outpost));
        turn(&mut g, P1, &[id::MILITIA], &[]);
        g.play(id::MILITIA);
        assert_eq!(g.asks().unwrap().0, P1);
    }

    #[test]
    fn a_moat_may_still_be_shown() {
        let mut g = start(&["Lighthouse", "Militia", "Moat"], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        turn(&mut g, P1, &[id::MILITIA], &[]);
        g.arrange(P0, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
        g.play(id::MILITIA);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 1)));
        for c in [Choice::Stop, card(id::MOAT)] {
            let mut g = g;
            g.step(c);
            assert_eq!((g.asks().unwrap().0, hand(&g, P0)), (P1, 5));
        }
    }

    #[test]
    fn an_attack_played_where_it_lies_misses_too() {
        let mut g = start(&["Lighthouse", "Militia", "Overlord", "Band of Misfits"], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = g;
            turn(&mut g, P1, &[by], &[]);
            g.play(by);
            if g.legal().contains(&card(id::MILITIA)) {
                g.step(card(id::MILITIA));
            }
            assert_eq!((g.asks().unwrap().0, hand(&g, P0), g.coins()), (P1, 5, 2));
        }
    }

    #[test]
    fn a_reckless_attack_misses_both_times() {
        let mut g = traits(&["Lighthouse", "Witch"], &[], &[("Reckless", "Witch")], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        turn(&mut g, P1, &[id::WITCH], &[]);
        g.play(id::WITCH);
        assert_eq!((curses(&g), hand(&g, P1)), ([0, 0], 4));
    }

    #[test]
    fn by_a_way_it_leaves_nothing() {
        let mut g = traits(&["Lighthouse", "Militia"], &["Way of the Sheep"], &[], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        g.step(card(id::WAY_OF_THE_SHEEP));
        assert_eq!((g.coins(), g.actions(), g.pending()), (2, 0, 0));
        turn(&mut g, P1, &[id::MILITIA], &[]);
        assert_eq!(in_play(&g, P0, id::LIGHTHOUSE), 0);
        g.play(id::MILITIA);
        g.step(Choice::Stop);
        assert!(g.asks().unwrap().0 == P0 || hand(&g, P0) == 3);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P0, 0));
    }

    /// Played in P1's possessed turn it is P1's: P1's own turn follows at once and ends it.
    #[test]
    fn in_a_possessed_turn_it_belongs_to_the_possessed_player() {
        let mut g = possessed(&["Lighthouse", "Militia"], &[id::LIGHTHOUSE], &COPPERS);
        g.play(id::LIGHTHOUSE);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.coins()), (P1, TurnKind::Normal, 1));
        turn(&mut g, P0, &[id::MILITIA], &[]);
        assert!(struck(&mut g));
    }

    /// P0's Lighthouse covers P0 through P1's possessed turn and P1's own turn after it.
    #[test]
    fn the_possessor_is_covered_from_the_possessed_player_s_attack() {
        let mut g = start(&["Lighthouse", "Militia", "Possession"], &[id::LIGHTHOUSE, id::POSSESSION]);
        g.play(id::LIGHTHOUSE);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Possessed);
        for kind in [TurnKind::Possessed, TurnKind::Normal] {
            assert_eq!((g.turn().0, g.turn().1), (P1, kind));
            turn(&mut g, P1, &[id::MILITIA], &[]);
            g.play(id::MILITIA);
            assert_eq!((g.asks().unwrap().0, hand(&g, P0)), (P1, 5), "{kind:?}");
            g.next_turn();
        }
        assert_eq!((g.turn().0, g.coins()), (P0, 1));
    }

    /// The possessed player's turn is a turn of its own: the coin comes and the cover ends.
    #[test]
    fn a_possessed_turn_of_the_owner_ends_it() {
        let mut g = start(&["Lighthouse", "Militia", "Possession"], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        turn(&mut g, P1, &[id::POSSESSION], &[]);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.coins()), (P0, TurnKind::Possessed, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.coins()), (P0, TurnKind::Normal, 0));
        assert_eq!(in_play(&g, P0, id::LIGHTHOUSE), 0);
    }

    #[test]
    fn with_a_coin_token_the_next_turn_s_coin_takes_it_away() {
        let mut g = traits(&["Lighthouse", "Militia"], &["Ball"], &[], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        g.next_turn();
        let marks = g.tokens(P0);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.tokens(P0)), (P0, 1, marks));
    }

    #[test]
    fn both_players_have_one_and_each_ends_with_its_owner_s_turn() {
        let mut g = start(&["Lighthouse", "Militia"], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        turn(&mut g, P1, &[id::LIGHTHOUSE], &[]);
        g.play(id::LIGHTHOUSE);
        turn(&mut g, P0, &[id::LIGHTHOUSE, id::MILITIA], &[]);
        g.play(id::LIGHTHOUSE);
        assert!(!struck(&mut g), "P1 is still covered");
        turn(&mut g, P1, &[id::MILITIA], &[]);
        assert!(!struck(&mut g), "P0 by its second one");
        turn(&mut g, P0, &[id::MILITIA], &[]);
        assert!(struck(&mut g), "P1's is over");
    }

    /// The Attack is no more than its play: a Hag and an Enchantress played into the cover never
    /// reach its owner, not even after it has ended.
    #[test]
    fn a_lasting_attack_played_into_it_never_reaches_its_owner() {
        let mut g = start(&["Lighthouse", "Swamp Hag", "Enchantress", "Village", "Smithy"], &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        turn(&mut g, P1, &[id::VILLAGE, id::SWAMP_HAG, id::ENCHANTRESS], &[]);
        g.play(id::VILLAGE);
        g.play(id::SWAMP_HAG);
        g.play(id::ENCHANTRESS);
        turn(&mut g, P0, &[id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!((hand(&g, P0), g.actions()), (3, 0));
        shop(&mut g, P0, &[], 2);
        buy(&mut g, P0, id::SILVER);
        assert_eq!(curses(&g), [0, 0]);
        g.next_turn();
        assert_eq!(g.turn().0, P1);
        assert_eq!(offered(&g.legal()), [Some("Swamp Hag"), Some("Enchantress")], "the owner orders the two");
        g.step(card(id::SWAMP_HAG));
        assert_eq!((g.coins(), hand(&g, P1)), (3, 7), "the owner's own part stays");
    }

    /// And one played after a lasting Attack does not lift it.
    #[test]
    fn it_does_not_lift_an_attack_already_played() {
        let mut g = start(&["Lighthouse", "Swamp Hag"], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        turn(&mut g, P1, &[id::LIGHTHOUSE], &[]);
        g.play(id::LIGHTHOUSE);
        g.until(P1, Phase::Buy);
        g.add_coins(9);
        g.set_buys(2);
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 1]);
    }

    /// The first play takes a Way, the second its own instructions, by a Throne Room that is not
    /// in play: what the second set up is lost at the turn's end, and nothing else protects.
    #[test]
    fn a_lost_play_protects_no_longer_than_its_turn() {
        let piles = ["Lighthouse", "Band of Misfits", "Throne Room", "Village", "Militia"];
        let mut g = traits(&piles, &["Way of the Sheep"], &[], &[id::BAND_OF_MISFITS, id::LIGHTHOUSE]);
        g.play(id::BAND_OF_MISFITS);
        g.step(Choice::Stop);
        g.step(card(id::THRONE_ROOM));
        g.step(Choice::Stop);
        g.step(card(id::LIGHTHOUSE));
        g.step(card(id::WAY_OF_THE_SHEEP));
        assert_eq!(g.coins(), 2, "the Way's coins");
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.actions()), (3, 1));
        turn(&mut g, P1, &[id::MILITIA], &[]);
        assert_eq!(hand(&g, P0), 5);
        g.play(id::MILITIA);
        g.step(Choice::Stop);
        assert_eq!(hand(&g, P0), 3, "the Militia reaches its victim, whose equal cards leave no choice");
    }
}

mod swamp_hag {
    use super::*;

    #[test]
    fn each_card_bought_brings_a_curse_and_the_owner_three_coins_later() {
        let mut g = start(&["Swamp Hag", "Village"], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        assert_eq!((g.actions(), g.coins(), curses(&g)), (0, 0, [0, 0]));
        g.until(P0, Phase::Buy);
        g.add_coins(9);
        g.set_buys(2);
        buy(&mut g, P0, id::SILVER);
        assert_eq!(curses(&g), [0, 0], "not its owner");
        shop(&mut g, P1, &[], 4);
        for (n, c) in [(1, id::SILVER), (2, id::COPPER)] {
            buy(&mut g, P1, c);
            assert_eq!(curses(&g), [0, n]);
        }
        buy(&mut g, P1, id::CURSE);
        assert_eq!(curses(&g), [0, 4], "a Curse bought brings one more and no third");
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), in_play(&g, P0, id::SWAMP_HAG)), (P0, 3, 1));
        shop(&mut g, P1, &[], 2);
        assert_eq!(in_play(&g, P0, id::SWAMP_HAG), 0);
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 0], "over; the old Curses went with the hand");
    }

    #[test]
    fn as_many_curses_as_plays_and_as_the_pile_has() {
        for by in [id::THRONE_ROOM, id::SWAMP_HAG] {
            let mut g = start(&["Swamp Hag", "Throne Room"], &[by, id::SWAMP_HAG]);
            g.set_actions(2);
            g.play(by);
            if by == id::THRONE_ROOM {
                g.step(card(id::SWAMP_HAG));
            } else {
                g.play(id::SWAMP_HAG);
            }
            let mut few = g;
            shop(&mut g, P1, &[], 3);
            buy(&mut g, P1, id::SILVER);
            assert_eq!(curses(&g), [0, 2], "{}", by.name());
            buy(&mut g, P1, id::SILVER);
            assert_eq!(curses(&g), [0, 4]);
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P0, 6));
            few.drain(id::CURSE, 9);
            shop(&mut few, P1, &[], 3);
            buy(&mut few, P1, id::SILVER);
            assert_eq!(curses(&few), [0, 1]);
            buy(&mut few, P1, id::SILVER);
            assert_eq!((curses(&few), few.count(Loc::Discard(P1), id::SILVER)), ([0, 1], 2));
        }
    }

    #[test]
    fn a_gain_that_is_no_purchase_brings_nothing() {
        let piles = ["Swamp Hag", "Workshop", "Haggler", "Port", "Village"];
        let mut g = start(&piles, &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        turn(&mut g, P1, &[id::VILLAGE, id::WORKSHOP, id::HAGGLER], &[]);
        g.play(id::VILLAGE);
        g.play(id::WORKSHOP);
        g.step(card(id::SILVER));
        assert_eq!(curses(&g), [0, 0]);
        g.play(id::HAGGLER);
        g.until(P1, Phase::Buy);
        g.add_coins(20);
        g.set_buys(3);
        g.step(card(id::DUCHY));
        while g.asks() != Some((P1, Asker::Turn(Phase::Buy), 0)) {
            let c = if g.asks().unwrap().1 == Asker::Card(id::HAGGLER) { card(id::SILVER) } else { g.legal()[0] };
            g.step(c);
        }
        assert_eq!((curses(&g), g.count(Loc::Discard(P1), id::SILVER)), ([0, 1], 2));
        let ports = g.count(Loc::Supply, id::PORT);
        g.step(card(id::PORT));
        while g.asks() != Some((P1, Asker::Turn(Phase::Buy), 0)) {
            let c = if g.asks().unwrap().1 == Asker::Card(id::HAGGLER) { card(id::COPPER) } else { g.legal()[0] };
            g.step(c);
        }
        assert_eq!((ports - g.count(Loc::Supply, id::PORT), curses(&g)), (2, [0, 2]), "one for the Port bought");
    }

    #[test]
    fn an_event_and_the_card_it_gains_bring_nothing() {
        let mut g = traits(&["Swamp Hag"], &["Banquet"], &[], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        shop(&mut g, P1, &[], 2);
        g.step(card(id::BANQUET));
        while g.asks() != Some((P1, Asker::Turn(Phase::Buy), 0)) {
            g.step(card(id::SWAMP_HAG));
        }
        assert_eq!((g.count(Loc::Discard(P1), id::SWAMP_HAG), curses(&g)), (1, [0, 0]));
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 1]);
    }

    #[test]
    fn a_moat_shown_at_the_play_and_only_then_keeps_the_curses_away() {
        for shown in [true, false] {
            let mut g = start(&["Swamp Hag", "Moat"], &[id::SWAMP_HAG]);
            g.arrange(P1, &[id::MOAT], &COPPERS, &[], &[]);
            g.play(id::SWAMP_HAG);
            g.step(if shown { card(id::MOAT) } else { Choice::Stop });
            shop(&mut g, P1, &[id::MOAT], 2);
            g.step(card(id::SILVER));
            assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Buy), 0)));
            assert_eq!(curses(&g), [0, u8::from(!shown)]);
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P0, 3));
        }
    }

    /// Of a Throne Room's two plays a Moat may stop one.
    #[test]
    fn a_moat_stops_the_play_it_was_shown_to() {
        let mut g = start(&["Swamp Hag", "Moat", "Throne Room"], &[id::THRONE_ROOM, id::SWAMP_HAG]);
        g.arrange(P1, &[id::MOAT], &COPPERS, &[], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SWAMP_HAG));
        for first in [true, false] {
            let mut g = g;
            for shown in [first, !first] {
                g.step(if shown { card(id::MOAT) } else { Choice::Stop });
            }
            shop(&mut g, P1, &[], 2);
            buy(&mut g, P1, id::SILVER);
            assert_eq!(curses(&g), [0, 1], "{first}");
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P0, 6));
        }
    }

    /// Q-0102: the possessed player buys and does not gain; the possessor gains and is the
    /// Attack's owner. In P1's own turn after it the effect still holds.
    #[test]
    fn a_possessed_purchase_brings_nobody_a_curse() {
        let mut g = start(&["Swamp Hag", "Possession"], &[id::SWAMP_HAG, id::POSSESSION]);
        g.set_actions(2);
        g.play(id::SWAMP_HAG);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Possessed);
        shop(&mut g, P1, &[], 2);
        buy(&mut g, P1, id::GOLD);
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), curses(&g)), (1, [0, 0]));
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));
        shop(&mut g, P1, &[], 2);
        buy(&mut g, P1, id::GOLD);
        assert_eq!(curses(&g), [0, 1]);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P0, 3));
    }

    /// The Hag of the possessed player is P1's: the possessor is the other player, but P1's own
    /// turn follows and ends it before the possessor buys anything.
    #[test]
    fn played_in_a_possessed_turn_it_is_the_possessed_player_s() {
        let mut g = possessed(&["Swamp Hag", "Moat"], &[id::SWAMP_HAG], &COPPERS);
        g.play(id::SWAMP_HAG);
        g.until(P1, Phase::Buy);
        g.add_coins(9);
        g.set_buys(2);
        buy(&mut g, P1, id::SILVER);
        assert_eq!((curses(&g), g.count(Loc::Discard(P0), id::SILVER)), ([0, 0], 1), "gained, not bought, by P0");
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.coins()), (P1, TurnKind::Normal, 3));
        shop(&mut g, P0, &[], 2);
        buy(&mut g, P0, id::SILVER);
        assert_eq!(curses(&g), [0, 0]);
    }

    #[test]
    fn it_covers_both_turns_of_the_victim_and_none_after_the_owner_s_extra_turn() {
        let piles = ["Swamp Hag", "Outpost", "Village"];
        let mut g = start(&piles, &[id::SWAMP_HAG, id::OUTPOST]);
        g.set_actions(2);
        let mut own = g;
        g.play(id::SWAMP_HAG);
        turn(&mut g, P1, &[id::OUTPOST], &[]);
        g.play(id::OUTPOST);
        for kind in [TurnKind::Normal, TurnKind::Outpost] {
            assert_eq!((g.turn().0, g.turn().1), (P1, kind));
            shop(&mut g, P1, &[], 2);
            buy(&mut g, P1, id::SILVER);
            assert_eq!(curses(&g), [0, 1], "{kind:?}");
            g.next_turn();
        }
        assert_eq!((g.turn().0, g.coins()), (P0, 3));

        own.play(id::SWAMP_HAG);
        own.play(id::OUTPOST);
        own.next_turn();
        assert_eq!((own.turn().0, own.turn().1, own.coins()), (P0, TurnKind::Outpost, 3));
        shop(&mut own, P1, &[], 2);
        assert_eq!([id::SWAMP_HAG, id::OUTPOST].map(|c| in_play(&own, P0, c)), [0, 0]);
        buy(&mut own, P1, id::SILVER);
        assert_eq!(curses(&own), [0, 0]);
        own.next_turn();
        assert_eq!((own.turn().0, own.coins()), (P0, 0));
    }

    #[test]
    fn hags_of_both_players_strike_the_other_alone() {
        let mut g = start(&["Swamp Hag"], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        turn(&mut g, P1, &[id::SWAMP_HAG], &[]);
        g.play(id::SWAMP_HAG);
        g.until(P1, Phase::Buy);
        g.add_coins(9);
        g.set_buys(2);
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 1]);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P0, 3));
        shop(&mut g, P0, &[], 2);
        buy(&mut g, P0, id::SILVER);
        assert_eq!(curses(&g)[0], 1);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P1, 3));
        shop(&mut g, P1, &[], 2);
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g)[1], 0);
    }

    #[test]
    fn by_a_way_nothing_lasts() {
        let mut g = traits(&["Swamp Hag"], &["Way of the Sheep"], &[], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        g.step(card(id::WAY_OF_THE_SHEEP));
        assert_eq!(g.pending(), 0);
        shop(&mut g, P1, &[], 2);
        assert_eq!(in_play(&g, P0, id::SWAMP_HAG), 0);
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 0]);
        g.next_turn();
        assert_eq!(g.coins(), 0);
    }

    #[test]
    fn reckless_it_strikes_twice_and_returns_a_turn_later() {
        let mut g = traits(&["Swamp Hag"], &[], &[("Reckless", "Swamp Hag")], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        shop(&mut g, P1, &[], 2);
        assert_eq!((in_play(&g, P0, id::SWAMP_HAG), g.count(Loc::Supply, id::SWAMP_HAG)), (1, 9));
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 2]);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P0, 6));
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::SWAMP_HAG), 10);
    }

    #[test]
    fn played_again_by_a_royal_carriage_both_stay_and_strike_twice() {
        let mut g = start(&["Swamp Hag", "Royal Carriage"], &[id::SWAMP_HAG]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::SWAMP_HAG);
        g.call_carriage();
        shop(&mut g, P1, &[], 2);
        assert_eq!([id::SWAMP_HAG, id::ROYAL_CARRIAGE].map(|c| in_play(&g, P0, c)), [1, 1]);
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 2]);
        g.next_turn();
        assert_eq!(g.coins(), 6);
        g.next_turn();
        assert_eq!([id::SWAMP_HAG, id::ROYAL_CARRIAGE].map(|c| in_play(&g, P0, c)), [0, 0]);
    }

    /// Q-0020: the Throne Room played in the Supply is not in play at the turn's end, so what its
    /// second play set up for later is lost with the turn: one Curse a purchase, and three coins.
    #[test]
    fn a_second_play_by_a_supply_throne_room_is_lost_at_the_turn_s_end() {
        let piles = ["Swamp Hag", "Band of Misfits", "Throne Room", "Village"];
        let mut g = start(&piles, &[id::BAND_OF_MISFITS, id::SWAMP_HAG]);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::SWAMP_HAG));
        shop(&mut g, P1, &[], 2);
        assert_eq!([id::SWAMP_HAG, id::BAND_OF_MISFITS].map(|c| in_play(&g, P0, c)), [1, 0]);
        buy(&mut g, P1, id::SILVER);
        assert_eq!(curses(&g), [0, 1]);
        g.next_turn();
        assert_eq!(g.coins(), 3);
    }

    /// The Curse is a gain like any other: a Watchtower answers it, and the card bought, apart.
    #[test]
    fn a_watchtower_answers_the_curse() {
        let mut g = start(&["Swamp Hag", "Watchtower"], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        shop(&mut g, P1, &[id::WATCHTOWER], 2);
        let trash = g.count(Loc::Trash, id::CURSE);
        g.step(card(id::SILVER));
        let mut ends = std::collections::BTreeSet::new();
        let mut open = vec![g];
        while let Some(g) = open.pop() {
            if g.asks() == Some((P1, Asker::Turn(Phase::Buy), 0)) {
                ends.insert((g.count(Loc::Trash, id::CURSE) - trash, curses(&g)[1], g.count(Loc::Deck(P1), id::CURSE)));
                continue;
            }
            for c in g.legal() {
                let mut next = g;
                next.step(c);
                open.push(next);
            }
        }
        assert_eq!(ends.into_iter().collect::<Vec<_>>(), [(0, 1, 0), (0, 1, 1), (1, 0, 0)]);
    }

    #[test]
    fn a_card_bought_for_debt_counts() {
        let mut g = start(&["Swamp Hag", "City Quarter"], &[id::SWAMP_HAG]);
        g.play(id::SWAMP_HAG);
        shop(&mut g, P1, &[], 2);
        buy(&mut g, P1, id::CITY_QUARTER);
        assert_eq!((curses(&g), g.debt(P1)), ([0, 1], 8));
    }
}

mod enchantress {
    use super::*;

    const PILES: [&str; 6] = ["Enchantress", "Village", "Smithy", "Throne Room", "Caravan", "Militia"];

    /// P0 has played one Enchantress; P1's next turn, holding `held`.
    fn under(g: &mut Game, held: &[CardId]) {
        turn(g, P0, &[id::ENCHANTRESS], &[]);
        g.play(id::ENCHANTRESS);
        assert_eq!((g.actions(), hand(g, P0)), (0, 0));
        turn(g, P1, held, &[]);
    }

    #[test]
    fn the_first_action_gives_a_card_and_an_action_and_the_second_its_own() {
        let mut g = Game::new(&PILES);
        under(&mut g, &[id::SMITHY, id::SMITHY]);
        g.play(id::SMITHY);
        assert_eq!((hand(&g, P1), g.actions()), (2, 1));
        g.play(id::SMITHY);
        assert_eq!((hand(&g, P1), g.actions()), (4, 0));
        g.next_turn();
        assert_eq!((g.turn().0, hand(&g, P0), in_play(&g, P0, id::ENCHANTRESS)), (P0, 7, 1));
        turn(&mut g, P0, &[id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P0), 3, "its owner is not touched");
        turn(&mut g, P1, &[id::SMITHY], &[]);
        assert_eq!(in_play(&g, P0, id::ENCHANTRESS), 0);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 3, "over");
    }

    #[test]
    fn two_of_them_and_a_throne_room_touch_one_action_a_turn() {
        for by in [id::ENCHANTRESS, id::THRONE_ROOM] {
            let mut g = start(&PILES, &[by, id::ENCHANTRESS]);
            g.set_actions(2);
            g.play(by);
            if by == id::THRONE_ROOM {
                g.step(card(id::ENCHANTRESS));
            } else {
                g.play(id::ENCHANTRESS);
            }
            turn(&mut g, P1, &[id::SMITHY, id::SMITHY], &[]);
            g.play(id::SMITHY);
            assert_eq!((hand(&g, P1), g.actions()), (2, 1));
            g.play(id::SMITHY);
            assert_eq!(hand(&g, P1), 4);
            g.next_turn();
            assert_eq!((g.turn().0, hand(&g, P0)), (P0, 9));
        }
    }

    #[test]
    fn a_throne_room_replaced_plays_nothing() {
        let mut g = Game::new(&PILES);
        under(&mut g, &[id::THRONE_ROOM, id::SMITHY]);
        g.play(id::THRONE_ROOM);
        assert_eq!((g.asks(), hand(&g, P1), g.actions()), (Some((P1, Asker::Turn(Phase::Action), 0)), 2, 1));
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 4);
    }

    #[test]
    fn a_duration_replaced_goes_at_once_and_leaves_nothing() {
        let piles = ["Enchantress", "Caravan", "Lighthouse", "Swamp Hag", "Outpost", "Militia"];
        for d in [id::CARAVAN, id::LIGHTHOUSE, id::SWAMP_HAG, id::OUTPOST, id::ENCHANTRESS] {
            let mut g = Game::new(&piles);
            under(&mut g, &[d]);
            let before = g.pending();
            g.play(d);
            assert_eq!((hand(&g, P1), g.actions(), g.coins(), g.pending()), (1, 1, 0, before), "{}", d.name());
            g.next_turn();
            assert_eq!((g.turn().0, g.count(Loc::Discard(P1), d)), (P0, 1), "{}", d.name());
            turn(&mut g, P0, &[id::MILITIA], &[]);
            assert!(struck(&mut g), "{}: no cover", d.name());
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P1, 0), "{}", d.name());
            assert_eq!(hand(&g, P1), 3, "{}", d.name());
        }
    }

    #[test]
    fn an_attack_replaced_opens_its_window_and_does_nothing() {
        let mut g = Game::new(&["Enchantress", "Militia", "Moat"]);
        under(&mut g, &[id::MILITIA]);
        g.arrange(P0, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
        g.play(id::MILITIA);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 1)));
        g.step(Choice::Stop);
        assert_eq!((g.asks().unwrap().0, hand(&g, P0), g.coins(), hand(&g, P1)), (P1, 4, 0, 1));
    }

    #[test]
    fn a_moat_at_the_play_keeps_the_holder_out() {
        for shown in [true, false] {
            let mut g = start(&["Enchantress", "Moat", "Smithy"], &[id::ENCHANTRESS]);
            g.arrange(P1, &[id::MOAT], &COPPERS, &[], &[]);
            g.play(id::ENCHANTRESS);
            g.step(if shown { card(id::MOAT) } else { Choice::Stop });
            turn(&mut g, P1, &[id::SMITHY], &[]);
            g.play(id::SMITHY);
            assert_eq!(hand(&g, P1), if shown { 3 } else { 1 });
            g.next_turn();
            assert_eq!(hand(&g, P0), 7);
        }
    }

    #[test]
    fn a_way_or_the_card_and_action_never_both_nor_the_card_s_own() {
        let mut g = Game::traits(&PILES, &["Way of the Sheep"], &[]);
        turn(&mut g, P0, &[id::ENCHANTRESS], &[]);
        g.play(id::ENCHANTRESS);
        g.step(Choice::Stop);
        turn(&mut g, P1, &[id::SMITHY, id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!(g.legal(), [id::ENCHANTRESS, id::WAY_OF_THE_SHEEP].map(card));
        let mut way = g;
        way.step(card(id::WAY_OF_THE_SHEEP));
        assert_eq!((way.coins(), way.actions(), hand(&way, P1)), (2, 0, 1));
        way.set_actions(1);
        way.next_turn();
        g.step(card(id::ENCHANTRESS));
        assert_eq!((g.coins(), g.actions(), hand(&g, P1)), (0, 1, 2));
        g.play(id::SMITHY);
        g.step(Choice::Stop);
        assert_eq!((g.actions(), hand(&g, P1)), (0, 4), "the second play is its own");
    }

    /// The Way of the Mouse taken in place of the replacement: the card set aside is played as
    /// the second Action of the turn, so it does what it says.
    #[test]
    fn the_mouse_s_card_is_the_second_play() {
        let mut g = Game::mouse(&["Enchantress", "Smithy"], "Village", Rules::default(), 17);
        turn(&mut g, P0, &[id::ENCHANTRESS], &[]);
        g.play(id::ENCHANTRESS);
        g.step(Choice::Stop);
        turn(&mut g, P1, &[id::SMITHY], &[]);
        g.play(id::SMITHY);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.actions(), hand(&g, P1)), (2, 1));
    }

    #[test]
    fn a_card_that_plays_from_the_supply_picks_nothing() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = Game::new(&["Enchantress", "Village", "Smithy", "Overlord", "Band of Misfits"]);
            under(&mut g, &[by, id::SMITHY]);
            g.play(by);
            assert_eq!((g.asks(), hand(&g, P1), g.actions()), (Some((P1, Asker::Turn(Phase::Action), 0)), 2, 1));
            g.play(id::SMITHY);
            assert_eq!(hand(&g, P1), 4);
        }
    }

    #[test]
    fn neither_plays_it_from_the_supply() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = start(&["Enchantress", "Village", "Lighthouse", "Overlord", "Band of Misfits"], &[by]);
            g.play(by);
            for c in [id::ENCHANTRESS, id::LIGHTHOUSE] {
                g.refused(card(c));
            }
        }
    }

    #[test]
    fn an_inherited_estate_is_replaced_and_the_next_is_not() {
        let mut g = Game::traits(&["Enchantress", "Smithy", "Village"], &["Inheritance"], &[]);
        g.set_heir(P1, id::SMITHY);
        under(&mut g, &[id::ESTATE, id::ESTATE]);
        g.play(id::ESTATE);
        assert_eq!((hand(&g, P1), g.actions()), (2, 1));
        g.play(id::ESTATE);
        assert_eq!((hand(&g, P1), g.actions()), (4, 0));
    }

    /// The Carriage plays the card again: the second play is the turn's second Action.
    #[test]
    fn a_carriage_after_the_first_play_gives_the_card_s_own() {
        let mut g = Game::new(&["Enchantress", "Lighthouse", "Royal Carriage", "Militia"]);
        g.to_mat(P1, id::ROYAL_CARRIAGE);
        under(&mut g, &[id::LIGHTHOUSE]);
        g.play(id::LIGHTHOUSE);
        g.call_carriage();
        assert_eq!((hand(&g, P1), g.actions(), g.coins()), (1, 2, 1));
        turn(&mut g, P0, &[id::MILITIA], &[]);
        assert_eq!([id::LIGHTHOUSE, id::ROYAL_CARRIAGE].map(|c| in_play(&g, P1, c)), [1, 1]);
        assert!(!struck(&mut g), "covered");
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P1, 1), "one of the two plays left a coin");
    }

    #[test]
    fn a_reserve_card_replaced_stays_in_play_and_is_discarded() {
        let mut g = Game::new(&["Enchantress", "Royal Carriage", "Ratcatcher"]);
        for c in [id::ROYAL_CARRIAGE, id::RATCATCHER] {
            under(&mut g, &[c]);
            g.play(c);
            assert_eq!((g.count(Loc::Tavern(P1), c), in_play(&g, P1, c), g.actions(), hand(&g, P1)), (0, 1, 1, 1));
            g.next_turn();
            assert_eq!(g.count(Loc::Discard(P1), c), 1);
        }
    }

    /// Reckless follows the card's own instructions twice; replaced, there are none to follow.
    #[test]
    fn a_reckless_card_replaced_gives_one_card_and_one_action() {
        let mut g = Game::traits(&PILES, &[], &[("Reckless", "Smithy")]);
        under(&mut g, &[id::SMITHY, id::SMITHY]);
        g.play(id::SMITHY);
        assert_eq!((hand(&g, P1), g.actions()), (2, 1));
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 7);
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::SMITHY), 10, "both returned");
    }

    #[test]
    fn a_reckless_enchantress_draws_four_and_touches_one_action() {
        let mut g = Game::traits(&PILES, &[], &[("Reckless", "Enchantress")]);
        under(&mut g, &[id::SMITHY, id::SMITHY]);
        g.play(id::SMITHY);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 4);
        g.next_turn();
        assert_eq!(hand(&g, P0), 9);
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::ENCHANTRESS), 10);
    }

    /// An Action played in the Buy phase or at Night is the turn's first all the same.
    #[test]
    fn the_first_action_may_come_in_the_buy_phase_or_at_night() {
        let mut g = Game::traits(&PILES, &["Toil"], &[]);
        under(&mut g, &[id::SMITHY, id::SMITHY]);
        g.until(P1, Phase::Buy);
        g.add_coins(9);
        for held in [2, 4] {
            g.step(card(id::TOIL));
            g.step(card(id::SMITHY));
            assert_eq!(hand(&g, P1), held);
        }

        let mut g = Game::new(&["Enchantress", "Werewolf", "Village"]);
        under(&mut g, &[id::WEREWOLF, id::WEREWOLF]);
        g.until(P1, Phase::Night);
        let hexes = g.hex_deck().len();
        g.play(id::WEREWOLF);
        assert_eq!((hand(&g, P1), g.hex_deck().len(), g.asks().unwrap().0), (2, hexes, P1));
        g.play(id::WEREWOLF);
        assert_eq!(g.hex_deck().len() + 1, hexes, "the second hexes");
    }

    #[test]
    fn a_treasure_or_a_night_card_played_first_does_not_use_it_up() {
        let mut g = Game::traits(&PILES, &["Toil"], &[]);
        under(&mut g, &[id::SILVER, id::SMITHY]);
        g.until(P1, Phase::Treasure);
        g.play(id::SILVER);
        assert_eq!((g.coins(), hand(&g, P1)), (2, 1));
        g.until(P1, Phase::Buy);
        g.step(card(id::TOIL));
        g.step(card(id::SMITHY));
        assert_eq!(hand(&g, P1), 1);
    }

    #[test]
    fn each_of_the_victim_s_turns_has_its_first_action() {
        let mut g = Game::new(&["Enchantress", "Outpost", "Village", "Smithy"]);
        under(&mut g, &[id::VILLAGE, id::OUTPOST]);
        g.play(id::VILLAGE);
        assert_eq!(g.actions(), 1);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Outpost));
        turn(&mut g, P1, &[id::SMITHY, id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 2);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 4);
    }

    #[test]
    fn the_owner_s_extra_turn_ends_it() {
        let mut g = start(&["Enchantress", "Outpost", "Smithy"], &[id::ENCHANTRESS, id::OUTPOST]);
        g.set_actions(2);
        g.play(id::ENCHANTRESS);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, hand(&g, P0)), (TurnKind::Outpost, 5));
        turn(&mut g, P1, &[id::SMITHY], &[]);
        assert_eq!(in_play(&g, P0, id::ENCHANTRESS), 0);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 3);
        g.next_turn();
        assert_eq!((g.turn().0, hand(&g, P0)), (P0, 5));
    }

    #[test]
    fn a_possessed_turn_has_its_first_action_and_the_own_turn_after_it_too() {
        let mut g = start(&["Enchantress", "Possession", "Smithy"], &[id::ENCHANTRESS, id::POSSESSION]);
        g.set_actions(2);
        g.play(id::ENCHANTRESS);
        g.play(id::POSSESSION);
        g.next_turn();
        for kind in [TurnKind::Possessed, TurnKind::Normal] {
            assert_eq!((g.turn().0, g.turn().1), (P1, kind));
            turn(&mut g, P1, &[id::SMITHY, id::SMITHY], &[]);
            g.play(id::SMITHY);
            g.play(id::SMITHY);
            assert_eq!(hand(&g, P1), 4, "{kind:?}");
            g.next_turn();
        }
        assert_eq!((g.turn().0, hand(&g, P0)), (P0, 7));
    }

    /// Played by the possessed player, it is P1's: P1's own turn follows, ends it and draws.
    #[test]
    fn played_in_a_possessed_turn_it_never_reaches_the_possessor() {
        let mut g = possessed(&["Enchantress", "Smithy"], &[id::ENCHANTRESS], &COPPERS);
        g.play(id::ENCHANTRESS);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, hand(&g, P1)), (P1, TurnKind::Normal, 7));
        turn(&mut g, P1, &[id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 3);
        turn(&mut g, P0, &[id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P0), 3);
    }

    #[test]
    fn each_player_s_touches_the_other() {
        let mut g = Game::new(&PILES);
        under(&mut g, &[id::VILLAGE, id::ENCHANTRESS]);
        g.play(id::VILLAGE);
        g.play(id::ENCHANTRESS);
        g.next_turn();
        assert_eq!((g.turn().0, hand(&g, P0)), (P0, 7));
        turn(&mut g, P0, &[id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P0), 1);
        turn(&mut g, P1, &[id::SMITHY], &[]);
        g.play(id::SMITHY);
        assert_eq!(hand(&g, P1), 3);
    }

    #[test]
    fn with_nothing_to_draw_the_action_alone() {
        let mut g = Game::new(&PILES);
        under(&mut g, &[id::SMITHY, id::VILLAGE]);
        g.arrange(P1, &[id::SMITHY, id::VILLAGE], &[], &[], &[]);
        g.play(id::SMITHY);
        assert_eq!((hand(&g, P1), g.actions()), (1, 1));
    }

    /// The replaced play still counts as one of its kind.
    #[test]
    fn a_crossroads_replaced_was_the_first_of_the_turn() {
        let mut g = Game::new(&["Enchantress", "Crossroads"]);
        under(&mut g, &[id::CROSSROADS, id::CROSSROADS, id::ESTATE]);
        g.play(id::CROSSROADS);
        assert_eq!((g.actions(), hand(&g, P1)), (1, 3));
        g.play(id::CROSSROADS);
        assert_eq!((g.actions(), hand(&g, P1)), (0, 3), "no three Actions more");
    }

    #[test]
    fn a_merchant_replaced_adds_no_coin() {
        let mut g = Game::new(&["Enchantress", "Merchant"]);
        under(&mut g, &[id::MERCHANT, id::SILVER]);
        g.play(id::MERCHANT);
        g.until(P1, Phase::Treasure);
        g.play(id::SILVER);
        assert_eq!(g.coins(), 2);
    }

    #[test]
    fn a_card_that_moves_itself_stays_when_replaced() {
        let mut g = Game::new(&["Enchantress", "Island", "Raze", "Treasure Map"]);
        for c in [id::ISLAND, id::RAZE, id::TREASURE_MAP] {
            under(&mut g, &[c, id::ESTATE]);
            g.play(c);
            assert_eq!((in_play(&g, P1, c), g.actions(), hand(&g, P1)), (1, 1, 2), "{}", c.name());
            g.next_turn();
        }
    }

    /// Neither the two cards of the owner nor the one of the replaced play is shown.
    #[test]
    fn the_cards_drawn_are_the_drawer_s_alone() {
        let w = worlds(&["Enchantress", "Smithy"], id::GOLD, id::SILVER, |g, x, y| {
            turn(g, P0, &[id::ENCHANTRESS], &[]);
            g.play(id::ENCHANTRESS);
            turn(g, P1, &[id::SMITHY, x, id::COPPER, id::COPPER], &[y]);
        });
        unseen(P0, w, &[card(id::SMITHY)]);
        let mut w = w;
        for g in &mut w {
            g.play(id::SMITHY);
        }
        assert_eq!(hand(&w[0], P1), 4);
        let w = worlds(&["Enchantress"], id::GOLD, id::SILVER, |g, x, y| {
            turn(g, P0, &[id::ENCHANTRESS], &[]);
            g.play(id::ENCHANTRESS);
            turn(g, P1, &[], &[]);
            g.arrange(P0, &[x, x, id::COPPER], &[&[y, y][..], &COPPERS].concat(), &[], &[]);
        });
        let after = w[0].turn().2 + 1;
        let mut done = false;
        let mut w = w;
        while !done {
            for g in &mut w {
                g.step(Choice::Stop);
            }
            assert!(w[0].s.observe(P1) == w[1].s.observe(P1));
            done = w[0].turn().2 == after;
        }
        assert_eq!(hand(&w[0], P0), 5);
    }
}

/// The three together, and what setup says of the kingdoms where a Duration might leave play.
mod together {
    use super::*;

    #[test]
    fn a_replaced_hag_brings_no_curse_and_the_second_does() {
        let mut g = start(&["Enchantress", "Swamp Hag", "Village"], &[id::ENCHANTRESS]);
        g.play(id::ENCHANTRESS);
        turn(&mut g, P1, &[id::SWAMP_HAG, id::SWAMP_HAG], &[]);
        g.play(id::SWAMP_HAG);
        g.play(id::SWAMP_HAG);
        shop(&mut g, P0, &[], 2);
        assert_eq!(in_play(&g, P1, id::SWAMP_HAG), 1);
        buy(&mut g, P0, id::SILVER);
        assert_eq!(curses(&g), [1, 0]);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P1, 3));
    }

    #[test]
    fn setup_refuses_a_way_that_moves_a_duration_played_twice() {
        for d in ["Lighthouse", "Swamp Hag", "Enchantress"] {
            for way in ["Way of the Horse", "Way of the Butterfly"] {
                for by in ["Throne Room", "King's Court", "Royal Carriage"] {
                    assert!(Kingdom::from_names(&[d, by], &[way]).is_err(), "{d} {by} {way}");
                }
                assert!(Kingdom::from_names(&[d], &[way]).is_ok(), "{d} {way}");
            }
        }
    }

    /// Both players see the same effects at work: what a play leaves is public.
    #[test]
    fn what_a_play_leaves_is_seen_by_both() {
        let piles = ["Enchantress", "Swamp Hag", "Lighthouse", "Village"];
        for c in [id::ENCHANTRESS, id::SWAMP_HAG, id::LIGHTHOUSE] {
            let sheep = |way: Choice| {
                let mut g = traits(&piles, &["Way of the Mole"], &[], &[c]);
                g.play(c);
                g.step(way);
                g.arrange(P0, &[], &COPPERS, &[], &[]);
                g
            };
            let (own, way) = (sheep(Choice::Stop), sheep(card(id::WAY_OF_THE_MOLE)));
            for p in [P0, P1] {
                assert!(own.s.observe(p) != way.s.observe(p), "{} {p:?}", c.name());
            }
        }
    }

    /// A Throne Room the Overlord plays from the Supply is not in play: what its second play sets up
    /// is lost at the end of the turn, what the first one set up stays (the February 2025 errata).
    #[test]
    fn of_a_supply_throne_room_s_two_plays_the_first_lasts() {
        let piles = ["Enchantress", "Swamp Hag", "Lighthouse", "Overlord", "Throne Room", "Militia"];
        for c in [id::ENCHANTRESS, id::SWAMP_HAG, id::LIGHTHOUSE] {
            let mut g = start(&piles, &[id::OVERLORD, c]);
            g.play(id::OVERLORD);
            g.step(card(id::THRONE_ROOM));
            g.step(card(c));
            assert_eq!((g.actions(), g.coins()), if c == id::LIGHTHOUSE { (2, 2) } else { (0, 0) });
            turn(&mut g, P1, &[id::MILITIA, id::MILITIA], &[]);
            assert_eq!([c, id::OVERLORD].map(|c| in_play(&g, P0, c)), [1, 0], "{}", c.name());
            match c {
                id::LIGHTHOUSE => assert!(!struck(&mut g)),
                id::ENCHANTRESS => {
                    assert!(!struck(&mut g), "the first is replaced");
                    assert!(struck(&mut g), "the second is not");
                }
                _ => {
                    shop(&mut g, P1, &[], 2);
                    buy(&mut g, P1, id::SILVER);
                    assert_eq!(curses(&g), [0, 1]);
                }
            }
            while g.turn().0 != P0 {
                g.next_turn();
            }
            let want = match c {
                id::LIGHTHOUSE => (1, 5),
                id::SWAMP_HAG => (3, 5),
                // Struck down to three, and two drawn.
                _ => (0, 5),
            };
            assert_eq!((g.coins(), hand(&g, P0)), want, "{}", c.name());
        }
    }

    /// A long purchase under two Hags: Hagglers, a Watchtower, a Port, a Hoard and Debt to pay, in
    /// every order, stays within the stack setup allows.
    #[test]
    fn the_deepest_purchase_stays_within_the_bound() {
        let piles = ["Swamp Hag", "Haggler", "Watchtower", "Port", "Hoard", "Collection", "Throne Room"];
        let mut g = start(&piles, &[id::THRONE_ROOM, id::SWAMP_HAG]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SWAMP_HAG));
        turn(&mut g, P1, &[id::HAGGLER, id::HOARD, id::COLLECTION, id::WATCHTOWER], &[]);
        g.play(id::HAGGLER);
        g.until(P1, Phase::Treasure);
        g.play(id::HOARD);
        g.play(id::COLLECTION);
        g.until(P1, Phase::Buy);
        g.add_coins(20);
        g.set_buys(2);
        let bounds = g.bounds(&piles);
        let mut worst = (0, 0);
        for c in [id::PORT, id::DUCHY, id::CURSE] {
            let mut n = 7u32;
            for _ in 0..400 {
                let mut g = g;
                let supply = g.count(Loc::Supply, id::CURSE);
                g.step(card(c));
                while g.asks() != Some((P1, Asker::Turn(Phase::Buy), 0)) {
                    let mut legal = g.legal();
                    legal.retain(|&x| x != card(id::CURSE));
                    n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    g.step(legal[(n >> 16) as usize % legal.len()]);
                }
                assert_eq!(supply - g.count(Loc::Supply, id::CURSE), 2 + u8::from(c == id::CURSE));
                worst = (worst.0.max(g.max.stack), worst.1.max(g.max.pending));
            }
        }
        println!("stack {} of {}, entries {} of {}", worst.0, bounds.0, worst.1, bounds.1);
        assert!(worst.0 <= bounds.0 && worst.1 <= bounds.1, "{worst:?} {bounds:?}");
    }

    /// The self-check plays its Enchantress games with every decision returned. Answered by the run
    /// loop, the forced ones lead to the same states: random games played both ways stay together.
    #[test]
    fn the_run_loop_s_own_answers_change_no_enchantress_game() {
        use crate::chance::Rng;
        use crate::selfcheck::{random_kingdom_with, Capped, LASTING_POOL};
        let same = |on: &crate::state::State, off: &crate::state::State| {
            let mut x = *off;
            x.rules = on.rules;
            (x.turn.returned, x.turn.return_first) = (on.turn.returned, on.turn.return_first);
            x == *on
        };
        let mut forced = 0;
        for seed in 0..60 {
            let mut rng = Rng::new(seed);
            let k = random_kingdom_with(&mut rng, &LASTING_POOL, "Enchantress");
            let (mut a, mut b) = (Capped::test(seed), Capped::test(seed));
            let mut on = k.start(Rules { auto_single: true }, &mut a).expect("a kingdom");
            let mut off = k.start(Rules { auto_single: false }, &mut b).expect("a kingdom");
            while on.turn.number < 60 {
                while !same(&on, &off) {
                    let legal = off.legal().as_slice().to_vec();
                    assert_eq!(legal.len(), 1, "seed {seed}, turn {}: the games part", on.turn.number);
                    forced += u32::from(legal[0] == card(id::ENCHANTRESS));
                    off.step(legal[0], &mut b).expect("the one choice");
                }
                if on.decision().is_none() {
                    break;
                }
                let legal = on.legal().as_slice().to_vec();
                let plays = legal.iter().copied().filter(|c| matches!(c, Choice::Card(_))).collect::<Vec<_>>();
                let from = if plays.is_empty() || rng.below(4) == 0 { &legal } else { &plays };
                let c = from[rng.below(from.len() as u32) as usize];
                on.step(c, &mut a).expect("legal");
                off.step(c, &mut b).expect("legal in both");
            }
        }
        assert!(forced > 20, "{forced} plays replaced");
    }

    /// The pools' kingdoms are large and their stack bounds far off. The smallest kingdoms with the
    /// three cards are where a frame not counted would pass its bound.
    #[test]
    fn small_kingdoms_stay_within_their_bounds() {
        use crate::selfcheck::{run, Agent, Config};
        let beside = ["Haggler", "Watchtower", "Throne Room", "Festival", "Witch", "Port", "Outpost"];
        let mut tightest = usize::MAX;
        for lasting in ["Swamp Hag", "Lighthouse", "Enchantress"] {
            // `Config` keeps its pool for the whole run of the tests, so the few made here are leaked.
            let pools = std::iter::once(vec![lasting]).chain(beside.iter().map(|&c| vec![lasting, c]));
            for pool in pools.map(|p| &*p.leak()) {
                for agent in [Agent::Uniform, Agent::Greedy] {
                    let r = run(&Config { games: 40, seed: 171, agent, turn_cap: 200, pool });
                    assert_eq!(r.failures(), 0, "{pool:?}: {r}");
                    let (m, bound) = (r.maxima.stack, r.maxima.stack_bound);
                    println!("{pool:?} stack {m} of {bound}");
                    tightest = tightest.min(bound - m);
                }
            }
        }
        println!("nearest to a bound: {tightest}");
    }
}
