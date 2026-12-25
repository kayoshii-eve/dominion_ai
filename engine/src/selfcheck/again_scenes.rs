//! Scenes for the cards that play a card again or play one from the deck, and for what a Moat
//! shown to one play covers. Each is written from `docs/rules/`, not from the cards' code.

use super::kit::*;

fn ready(piles: &[&str], ways: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = Game::traits(piles, ways, &[]);
    g.arrange(P0, hand, top, &[], &[]);
    g.action_phase();
    g
}

/// The first legal choice after which `is` holds.
fn choice(g: &Game, is: impl Fn(&Game) -> bool) -> Choice {
    g.legal()
        .into_iter()
        .find(|&c| {
            let mut h = *g;
            h.step(c);
            is(&h)
        })
        .unwrap_or_else(|| panic!("no such choice at {:?} among {:?}", g.asks(), g.legal()))
}

/// `p` faces the window of an Attack with a Moat to show, and shows it or not.
fn moat(g: &mut Game, p: Player, shown: bool) {
    let a = g.asks().expect("a decision");
    assert_eq!((a.0, a.2), (p, 1), "no Attack window: {a:?}");
    assert!(g.legal().contains(&card(id::MOAT)), "{:?}", g.legal());
    g.step(if shown { card(id::MOAT) } else { Choice::Stop });
}

fn hold_moat(g: &mut Game, p: Player) {
    g.arrange(p, &[id::MOAT, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
}

fn curses(g: &Game, p: Player) -> u8 {
    g.count(Loc::Discard(p), id::CURSE)
}

const HORSE: Choice = Choice::Card(id::WAY_OF_THE_HORSE);
const BUTTERFLY: Choice = Choice::Card(id::WAY_OF_THE_BUTTERFLY);

mod moat_and_lighthouse {
    use super::*;

    /// The card goes back to its pile in the first play; the second play is an Attack of its own,
    /// kept off by a Moat shown to it and by none shown to the first.
    #[test]
    fn a_play_after_the_card_went_back_is_answered_by_its_own_moat() {
        for by in [id::THRONE_ROOM, id::PROCESSION, id::KINGS_COURT, id::CROWN] {
            for shown in 0..4u8 {
                let piles = ["Throne Room", "Procession", "King's Court", "Crown", "Witch", "Moat", "Village"];
                let mut g = ready(&piles, &["Way of the Horse"], &[by, id::WITCH], &[id::COPPER; 12]);
                hold_moat(&mut g, P1);
                g.play(by);
                g.step(Choice::Stop);
                g.step(card(id::WITCH));
                moat(&mut g, P1, shown & 1 != 0);
                g.step(HORSE);
                assert_eq!((g.count(Loc::InPlay(P0), id::WITCH), curses(&g, P1)), (0, 0), "{}", by.name());
                moat(&mut g, P1, shown & 2 != 0);
                g.step(Choice::Stop);
                assert_eq!(curses(&g, P1), u8::from(shown & 2 == 0), "{} {shown}", by.name());
                if by == id::KINGS_COURT {
                    let before = curses(&g, P1);
                    moat(&mut g, P1, shown & 1 != 0);
                    g.step(Choice::Stop);
                    assert_eq!(curses(&g, P1) - before, u8::from(shown & 1 == 0), "the third play, {shown}");
                }
            }
        }
    }

    /// The card has left play in both plays, then another copy attacks: nothing shown before covers it.
    #[test]
    fn a_moat_shown_to_a_card_that_left_play_does_not_cover_the_next_attack() {
        let piles = ["Throne Room", "Witch", "Moat", "Village", "Militia"];
        let hand = [id::THRONE_ROOM, id::WITCH, id::WITCH, id::MILITIA];
        let mut g = ready(&piles, &["Way of the Horse"], &hand, &[id::COPPER; 12]);
        hold_moat(&mut g, P1);
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::WITCH));
        for _ in 0..2 {
            moat(&mut g, P1, true);
            g.step(HORSE);
        }
        g.play(id::WITCH);
        moat(&mut g, P1, false);
        g.step(Choice::Stop);
        assert_eq!(curses(&g, P1), 1);
        g.set_actions(1);
        g.play(id::MILITIA);
        moat(&mut g, P1, false);
        g.step(Choice::Stop);
        assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((P1, Asker::Card(id::MILITIA))));
    }

    /// An Attack whose Way plays another card, which plays another Attack: each is covered by the
    /// Moat shown to it alone.
    #[test]
    fn an_attack_inside_an_attack_has_its_own_moat() {
        for shown in 0..4u8 {
            let mut g = Game::mouse(&["Militia", "Moat", "Witch"], "Vassal", Rules::default(), 17);
            g.arrange(P0, &[id::MILITIA], &[id::WITCH, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
            hold_moat(&mut g, P1);
            g.action_phase();
            g.play(id::MILITIA);
            moat(&mut g, P1, shown & 1 != 0);
            g.step(card(id::WAY_OF_THE_MOUSE));
            g.step(card(id::WITCH));
            moat(&mut g, P1, shown & 2 != 0);
            g.step(Choice::Stop);
            assert_eq!((curses(&g, P1), g.size(Loc::Hand(P1))), (u8::from(shown & 2 == 0), 5), "{shown}");
        }
    }

    /// An Attack set aside for the Mouse: played by an Attack, from no place in play.
    #[test]
    fn an_attack_played_by_the_mouse_for_an_attack_has_its_own_moat() {
        for shown in 0..4u8 {
            let mut g = Game::mouse(&["Militia", "Moat"], "Swindler", Rules::default(), 17);
            g.arrange(P0, &[id::MILITIA], &[id::COPPER; 5], &[], &[]);
            hold_moat(&mut g, P1);
            g.action_phase();
            let deck = g.size(Loc::Deck(P1));
            g.play(id::MILITIA);
            moat(&mut g, P1, shown & 1 != 0);
            g.step(card(id::WAY_OF_THE_MOUSE));
            moat(&mut g, P1, shown & 2 != 0);
            assert_eq!(deck - g.size(Loc::Deck(P1)), u16::from(shown & 2 == 0), "{shown}");
        }
    }

    /// Two plays of an Attack from where it lies, by one card played twice.
    #[test]
    fn an_attack_played_where_it_lies_is_answered_play_by_play() {
        for by in [id::BAND_OF_MISFITS, id::ESTATE] {
            for twice in [id::THRONE_ROOM, id::CROWN, id::SPECIALIST, id::PROCESSION] {
                for shown in 0..4u8 {
                    let piles = ["Band of Misfits", "Swindler", "Moat", twice.name()];
                    let mut g = ready(&piles, &["Inheritance"], &[], &[]);
                    g.set_heir(P0, id::SWINDLER);
                    g.arrange(P0, &[twice, by], &[id::COPPER; 5], &[], &[]);
                    hold_moat(&mut g, P1);
                    g.action_phase();
                    g.play(twice);
                    g.step(card(by));
                    for i in 0..2 {
                        if g.asks().map(|a| a.1) == Some(Asker::Card(id::BAND_OF_MISFITS)) {
                            g.step(card(id::SWINDLER));
                        }
                        let now = shown >> i & 1 != 0;
                        let deck = g.size(Loc::Deck(P1));
                        moat(&mut g, P1, now);
                        let hit = deck - g.size(Loc::Deck(P1));
                        assert_eq!(hit, u16::from(!now), "{} {} {shown} {i}", by.name(), twice.name());
                        if hit > 0 {
                            g.step(card(id::CURSE));
                        }
                        if i == 0 && twice == id::SPECIALIST {
                            let again = choice(&g, |h| h.asks().is_some_and(|a| a.0 == P1 || a.1 == Asker::Card(by)));
                            g.step(again);
                        }
                    }
                }
            }
        }
    }

    /// The mark lasts as long as the play: an Attack that works later is answered when played.
    #[test]
    fn a_later_effect_is_kept_off_only_for_the_play_the_moat_answered() {
        for shown in 0..4u8 {
            let piles = ["Throne Room", "Enchantress", "Moat", "Smithy"];
            let mut g = ready(&piles, &[], &[id::THRONE_ROOM, id::ENCHANTRESS], &[id::COPPER; 12]);
            hold_moat(&mut g, P1);
            g.play(id::THRONE_ROOM);
            g.step(card(id::ENCHANTRESS));
            moat(&mut g, P1, shown & 1 != 0);
            moat(&mut g, P1, shown & 2 != 0);
            g.next_turn();
            g.arrange(P1, &[id::SMITHY], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.play(id::SMITHY);
            assert_eq!(g.size(Loc::Hand(P1)), if shown == 3 { 3 } else { 1 }, "{shown}");
        }
    }

    /// A Treasure that attacks, played twice in the Buy phase, and one played from the deck.
    #[test]
    fn an_attack_of_the_buy_phase_opens_its_window_for_each_play() {
        for shown in 0..4u8 {
            let mut g = ready(&["Crown", "Relic", "Moat"], &[], &[id::CROWN, id::RELIC], &[id::COPPER; 5]);
            hold_moat(&mut g, P1);
            g.until(P0, Phase::Treasure);
            g.play(id::CROWN);
            if g.asks().map(|a| a.1) == Some(Asker::Card(id::CROWN)) {
                g.step(card(id::RELIC));
            }
            moat(&mut g, P1, shown & 1 != 0);
            moat(&mut g, P1, shown & 2 != 0);
            assert_eq!((g.coins(), g.tokens(P1).2 != 0), (4, shown != 3), "{shown}");
        }
        for shown in [false, true] {
            let piles = ["Crystal Ball", "Witch", "Moat"];
            let mut g = ready(&piles, &[], &[id::CRYSTAL_BALL], &[id::WITCH, id::GOLD, id::GOLD, id::COPPER]);
            hold_moat(&mut g, P1);
            g.until(P0, Phase::Treasure);
            g.play(id::CRYSTAL_BALL);
            let play = choice(&g, |h| h.asks().is_some_and(|a| a.0 == P1));
            g.step(play);
            moat(&mut g, P1, shown);
            assert_eq!((curses(&g, P1), g.count(Loc::Hand(P0), id::GOLD)), (u8::from(!shown), 2));
        }
    }

    /// A Lighthouse guards against a play whose card has left play.
    #[test]
    fn a_lighthouse_keeps_off_a_play_whose_card_left_play() {
        let piles = ["Procession", "Witch", "Lighthouse", "Village"];
        for lit in [false, true] {
            let mut g = Game::traits(&piles, &["Way of the Horse"], &[]);
            g.next_turn();
            g.arrange(P1, &[id::LIGHTHOUSE], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            if lit {
                g.play(id::LIGHTHOUSE);
                g.step(Choice::Stop);
            }
            g.next_turn();
            g.arrange(P0, &[id::PROCESSION, id::WITCH], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.play(id::PROCESSION);
            g.step(Choice::Stop);
            g.step(card(id::WITCH));
            g.step(HORSE);
            g.step(Choice::Stop);
            assert_eq!(curses(&g, P1), u8::from(!lit));
        }
    }

    /// In a possessed turn the possessor answers the possessed player's Attack, play by play.
    #[test]
    fn in_a_possessed_turn_the_possessor_s_moat_covers_one_play() {
        for shown in 0..4u8 {
            let piles = ["Throne Room", "Witch", "Moat", "Possession"];
            let mut g = ready(&piles, &["Way of the Butterfly"], &[id::POSSESSION], &[id::COPPER; 10]);
            g.play(id::POSSESSION);
            g.step(Choice::Stop);
            g.next_turn();
            g.arrange(P1, &[id::THRONE_ROOM, id::WITCH], &[id::COPPER; 10], &[], &[]);
            hold_moat(&mut g, P0);
            g.action_phase();
            assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
            g.play(id::THRONE_ROOM);
            g.step(Choice::Stop);
            g.step(card(id::WITCH));
            moat(&mut g, P0, shown & 1 != 0);
            g.step(BUTTERFLY);
            while g.asks().is_some_and(|a| a.1 != Asker::Turn(Phase::Action)) {
                g.step(g.legal()[0]);
            }
            moat(&mut g, P0, shown & 2 != 0);
            g.step(Choice::Stop);
            assert_eq!((curses(&g, P0), curses(&g, P1)), (u8::from(shown & 2 == 0), 0), "{shown}");
        }
    }

    /// A Hex given to the others is kept off play by play as well.
    #[test]
    fn a_hex_of_a_play_whose_card_left_play_is_kept_off() {
        for shown in 0..4u8 {
            let piles = ["Throne Room", "Skulk", "Moat"];
            let mut g = ready(&piles, &["Way of the Horse"], &[id::THRONE_ROOM, id::SKULK], &[id::COPPER; 9]);
            g.set_hexes(&[id::DELUSION]);
            hold_moat(&mut g, P1);
            g.play(id::THRONE_ROOM);
            g.step(Choice::Stop);
            g.step(card(id::SKULK));
            moat(&mut g, P1, shown & 1 != 0);
            g.step(HORSE);
            moat(&mut g, P1, shown & 2 != 0);
            g.step(Choice::Stop);
            assert_eq!((g.states(P0).len(), g.states(P1).len()), (0, usize::from(shown & 2 == 0)), "{shown}");
        }
    }

    /// One play that follows its instructions twice is one Attack; two plays of it are two.
    #[test]
    fn a_reckless_attack_is_one_play() {
        for shown in 0..4u8 {
            let mut g = Game::traits(&["Throne Room", "Witch", "Moat"], &["Reckless"], &[("Reckless", "Witch")]);
            g.arrange(P0, &[id::THRONE_ROOM, id::WITCH], &[id::COPPER; 12], &[], &[]);
            hold_moat(&mut g, P1);
            g.action_phase();
            g.play(id::THRONE_ROOM);
            g.step(card(id::WITCH));
            moat(&mut g, P1, shown & 1 != 0);
            moat(&mut g, P1, shown & 2 != 0);
            assert_eq!(curses(&g, P1), 2 * (2 - shown.count_ones() as u8), "{shown}");
        }
    }

    /// Called again by a Royal Carriage, and chosen again under a Specialist: plays of their own.
    #[test]
    fn a_replay_by_a_carriage_or_a_specialist_is_answered_anew() {
        for shown in 0..4u8 {
            let mut g = ready(&["Royal Carriage", "Witch", "Moat"], &[], &[], &[]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.arrange(P0, &[id::WITCH], &[id::COPPER; 12], &[], &[]);
            hold_moat(&mut g, P1);
            g.action_phase();
            g.play(id::WITCH);
            moat(&mut g, P1, shown & 1 != 0);
            g.call_carriage();
            moat(&mut g, P1, shown & 2 != 0);
            assert_eq!(curses(&g, P1), 2 - shown.count_ones() as u8, "{shown}");

            let piles = ["Specialist", "Witch", "Moat"];
            let hand = [id::SPECIALIST, id::WITCH];
            let mut g = ready(&piles, &["Way of the Horse"], &hand, &[id::COPPER; 12]);
            hold_moat(&mut g, P1);
            g.play(id::SPECIALIST);
            g.step(Choice::Stop);
            g.step(card(id::WITCH));
            moat(&mut g, P1, shown & 1 != 0);
            g.step(HORSE);
            let again = choice(&g, |h| h.asks().is_some_and(|a| a.0 == P1));
            g.step(again);
            moat(&mut g, P1, shown & 2 != 0);
            g.step(Choice::Stop);
            assert_eq!(curses(&g, P1), u8::from(shown & 2 == 0), "{shown}");
        }
    }
}

mod procession {
    use super::*;

    const PILES: [&str; 9] =
        ["Procession", "Smithy", "Village", "Laboratory", "Caravan", "Merchant Ship", "Duke", "Crown", "Moat"];

    /// The play, the trash, then a gain of an Action costing exactly one more: a Duration and a
    /// card of two types may be gained, a Victory card may not.
    #[test]
    fn plays_twice_trashes_and_must_gain_exactly_one_more() {
        let mut g = ready(&PILES, &[], &[id::PROCESSION, id::SMITHY, id::CARAVAN, id::GOLD], &[id::COPPER; 9]);
        g.play(id::PROCESSION);
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")], "no Duration, no Treasure");
        let trash = g.count(Loc::Trash, id::SMITHY);
        g.step(card(id::SMITHY));
        assert_eq!((g.played(id::SMITHY), g.actions(), g.size(Loc::Hand(P0))), (2, 0, 8));
        assert_eq!(g.count(Loc::Trash, id::SMITHY), trash + 1);
        let mut names: Vec<_> = offered(&g.legal()).into_iter().flatten().collect();
        names.sort_unstable();
        assert_eq!(names, ["Crown", "Laboratory", "Merchant Ship"]);
        assert!(!g.legal().contains(&Choice::Stop), "the gain is required");
        g.step(card(id::MERCHANT_SHIP));
        assert_eq!((g.count(Loc::Discard(P0), id::MERCHANT_SHIP), g.count(Loc::InPlay(P0), id::SMITHY)), (1, 0));
    }

    #[test]
    fn stops_with_nothing_to_play_and_may_decline() {
        let mut g = ready(&PILES, &[], &[id::PROCESSION, id::CARAVAN, id::GOLD], &[id::COPPER; 9]);
        g.set_actions(2);
        g.play(id::PROCESSION);
        assert_eq!((g.asks(), g.played(id::CARAVAN)), (Some((P0, Asker::Turn(Phase::Action), 0)), 0));
        let mut g = ready(&PILES, &[], &[id::PROCESSION, id::SMITHY], &[id::COPPER; 9]);
        let before = g.count(Loc::Supply, id::LABORATORY);
        g.play(id::PROCESSION);
        g.step(Choice::Stop);
        assert_eq!((g.played(id::SMITHY), g.count(Loc::Hand(P0), id::SMITHY), g.size(Loc::Discard(P0))), (0, 1, 0));
        assert_eq!(g.count(Loc::Supply, id::LABORATORY), before);
    }

    #[test]
    fn with_no_card_at_the_cost_it_only_trashes() {
        let piles = ["Procession", "Smithy", "Laboratory", "Duke"];
        let mut g = ready(&piles, &[], &[id::PROCESSION, id::SMITHY], &[id::COPPER; 9]);
        let left = g.count(Loc::Supply, id::LABORATORY);
        g.drain(id::LABORATORY, left);
        let trash = g.count(Loc::Trash, id::SMITHY);
        g.play(id::PROCESSION);
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::Trash, id::SMITHY), g.size(Loc::Discard(P0))), (trash + 1, 0));
    }

    /// On itself: the inner card plays, trashes and gains twice, then is trashed for a five.
    #[test]
    fn on_itself_it_gains_three_times() {
        let hand = [id::PROCESSION, id::PROCESSION, id::VILLAGE, id::SMITHY];
        let mut g = ready(&["Procession", "Village", "Smithy", "Laboratory"], &[], &hand, &[id::COPPER; 12]);
        let was = [id::PROCESSION, id::VILLAGE, id::SMITHY].map(|c| g.count(Loc::Trash, c));
        g.play(id::PROCESSION);
        g.step(card(id::PROCESSION));
        g.step(card(id::VILLAGE));
        assert_eq!(offered(&g.legal()).len(), 2, "{:?}", g.legal());
        g.step(card(id::SMITHY));
        // The second play of the inner card finds the Smithy, the one Action left in hand.
        assert_eq!(g.count(Loc::Trash, id::PROCESSION), was[0]);
        g.step(card(id::SMITHY));
        let now = [id::PROCESSION, id::VILLAGE, id::SMITHY].map(|c| g.count(Loc::Trash, c));
        assert_eq!(now, was.map(|n| n + 1));
        assert_eq!((g.count(Loc::Discard(P0), id::LABORATORY), g.count(Loc::Discard(P0), id::SMITHY)), (2, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::PROCESSION), 1);
    }

    /// A card that left play in a play is not trashed, though a copy of it is in play, and the
    /// gain comes all the same.
    #[test]
    fn a_card_that_left_play_brings_the_gain_and_leaves_its_copy_alone() {
        let piles = ["Procession", "Mining Village", "Laboratory", "Village"];
        let mut g = ready(&piles, &["Tomb"], &[], &[]);
        g.to_play(P0, id::MINING_VILLAGE);
        g.arrange(P0, &[id::PROCESSION, id::MINING_VILLAGE], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        let trash = g.count(Loc::Trash, id::MINING_VILLAGE);
        let vp = g.vp_tokens()[0];
        g.play(id::PROCESSION);
        g.step(card(id::MINING_VILLAGE));
        let gone = choice(&g, |h| h.count(Loc::Trash, id::MINING_VILLAGE) == trash + 1);
        g.step(gone);
        assert_eq!(
            (g.count(Loc::Trash, id::MINING_VILLAGE), g.count(Loc::InPlay(P0), id::MINING_VILLAGE)),
            (trash + 1, 1)
        );
        assert_eq!((g.coins(), g.played(id::MINING_VILLAGE), g.vp_tokens()[0] - vp), (2, 2, 1));
        assert_eq!(g.count(Loc::Discard(P0), id::LABORATORY), 1);
    }

    /// Cards on a mat: Ratcatcher, Island and the Carriage move once and stay there.
    #[test]
    fn a_card_on_its_mat_is_not_trashed() {
        let piles = ["Procession", "Ratcatcher", "Village", "Royal Carriage", "Hunting Grounds", "Smithy"];
        for (c, gained) in [(id::RATCATCHER, id::VILLAGE), (id::ROYAL_CARRIAGE, id::HUNTING_GROUNDS)] {
            let mut g = ready(&piles, &[], &[id::PROCESSION, c], &[id::COPPER; 9]);
            let trash = g.count(Loc::Trash, c);
            g.play(id::PROCESSION);
            g.step(card(c));
            assert_eq!((g.count(Loc::Tavern(P0), c), g.count(Loc::Trash, c)), (1, trash), "{}", c.name());
            assert_eq!(g.count(Loc::Discard(P0), gained), 1, "{}", c.name());
        }
        // The Carriage is on the mat when the Procession is done: it plays the Procession again.
        let hand = [id::PROCESSION, id::ROYAL_CARRIAGE, id::SMITHY];
        let mut g = ready(&piles, &[], &hand, &[id::COPPER; 9]);
        g.play(id::PROCESSION);
        g.step(card(id::ROYAL_CARRIAGE));
        g.call_carriage();
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")]);
    }

    /// The first play sends the card back; the second plays another card, which lies where the
    /// first lay. That card is not the one to trash.
    #[test]
    fn a_card_played_into_the_place_of_the_one_that_left_is_not_trashed() {
        for by in [id::PROCESSION, id::THRONE_ROOM, id::CROWN] {
            let piles = ["Procession", "Throne Room", "Crown", "Vassal", "Smithy", "Laboratory", "Moat"];
            let top = [id::COPPER, id::COPPER, id::SMITHY, id::COPPER, id::COPPER, id::COPPER];
            let mut g = ready(&piles, &["Way of the Horse"], &[by, id::VASSAL], &top);
            let trash = g.count(Loc::Trash, id::SMITHY);
            g.play(by);
            g.step(Choice::Stop);
            g.step(card(id::VASSAL));
            g.step(HORSE);
            g.step(Choice::Stop);
            g.step(card(id::SMITHY));
            g.step(Choice::Stop);
            assert_eq!((g.count(Loc::InPlay(P0), id::SMITHY), g.count(Loc::Trash, id::SMITHY)), (1, trash));
            if by == id::PROCESSION {
                assert!(g.asks().is_some_and(|a| a.1 == Asker::Card(by)), "{:?}", g.asks());
                let names: Vec<_> = offered(&g.legal()).into_iter().flatten().collect();
                assert_eq!(names.len(), 3, "the fours: {names:?}");
            }
        }
    }

    /// The trash is answered before the gain.
    #[test]
    fn what_the_trash_brings_comes_before_the_gain() {
        let piles = ["Procession", "Rats", "Laboratory", "Crown", "Market Square", "Village"];
        let hand = [id::PROCESSION, id::RATS, id::MARKET_SQUARE, id::COPPER, id::COPPER, id::COPPER];
        let mut g = ready(&piles, &[], &hand, &[id::SILVER, id::SILVER, id::GOLD, id::GOLD]);
        g.play(id::PROCESSION);
        g.step(card(id::RATS));
        for _ in 0..2 {
            g.step(card(id::COPPER));
            while g.legal().contains(&Choice::Stop) {
                g.step(Choice::Stop);
            }
        }
        // The Rats is trashed: its card and the Market Square stand in one window.
        assert!(g.legal().contains(&card(id::MARKET_SQUARE)), "{:?} {:?}", g.asks(), g.legal());
        assert_eq!((g.count(Loc::Discard(P0), id::LABORATORY), g.count(Loc::Discard(P0), id::CROWN)), (0, 0));
        g.step(card(id::MARKET_SQUARE));
        while g.asks().is_some_and(|a| a.1 != Asker::Card(id::PROCESSION)) {
            g.step(g.legal()[0]);
        }
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Hand(P0), id::GOLD)), (1, 1));
        assert_eq!(offered(&g.legal()).len(), 2);
    }

    /// Costs read when the gain comes: a Bridge played twice makes everything two cheaper, a card
    /// that costs nothing brings one that costs one.
    #[test]
    fn the_cost_is_the_one_of_the_moment() {
        let piles = ["Procession", "Bridge", "Laboratory", "Smithy", "Village", "Moat", "Hunting Grounds"];
        let mut g = ready(&piles, &[], &[id::PROCESSION, id::BRIDGE], &[id::COPPER; 5]);
        g.play(id::PROCESSION);
        g.step(card(id::BRIDGE));
        assert_eq!(g.count(Loc::Discard(P0), id::LABORATORY), 1);
        // Two Bridges before: the Village costs 1 after two, the Moat 0; nothing below.
        let mut g = ready(&piles, &[], &[id::BRIDGE, id::BRIDGE, id::PROCESSION, id::BRIDGE], &[id::COPPER; 5]);
        g.set_actions(3);
        g.play(id::BRIDGE);
        g.play(id::BRIDGE);
        g.play(id::PROCESSION);
        g.step(card(id::BRIDGE));
        // Four cheaper: the Bridge costs 0, the five 1.
        assert_eq!(g.count(Loc::Discard(P0), id::LABORATORY), 1);
        let mut g = ready(&piles, &[], &[id::BRIDGE, id::BRIDGE, id::PROCESSION, id::MOAT], &[id::COPPER; 5]);
        g.set_actions(3);
        g.play(id::BRIDGE);
        g.play(id::BRIDGE);
        g.play(id::PROCESSION);
        g.step(card(id::MOAT));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1, "0, then 1: the printed three");
    }

    /// A pile made cheap by its Trait, on both sides of the comparison.
    #[test]
    fn a_cheap_pile_counts_at_its_cost_of_the_game() {
        let piles = ["Procession", "Smithy", "Laboratory", "Village"];
        let mut g = Game::traits(&piles, &["Cheap"], &[("Cheap", "Laboratory")]);
        g.arrange(P0, &[id::PROCESSION, id::SMITHY], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(id::PROCESSION);
        g.step(card(id::SMITHY));
        assert_eq!(g.size(Loc::Discard(P0)), 0, "nothing costs five");
        g.arrange(P0, &[id::PROCESSION, id::VILLAGE], &[id::COPPER; 9], &[], &[]);
        g.set_actions(1);
        if g.asks().map(|a| a.1) != Some(Asker::Turn(Phase::Action)) {
            g.action_phase();
        }
        g.play(id::PROCESSION);
        g.step(card(id::VILLAGE));
        assert!(g.legal().contains(&card(id::LABORATORY)), "a cheap five costs four: {:?}", g.legal());
    }

    /// A Potion in the cost is kept; Debt has nothing one coin above it here.
    #[test]
    fn a_potion_or_debt_cost_is_kept() {
        let piles = ["Procession", "University", "Familiar", "Village", "Engineer", "Smithy"];
        let mut g = ready(&piles, &[], &[id::PROCESSION, id::UNIVERSITY], &[id::COPPER; 9]);
        g.play(id::PROCESSION);
        g.step(card(id::UNIVERSITY));
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::UNIVERSITY)) {
            g.step(Choice::Stop);
        }
        assert_eq!(g.count(Loc::Discard(P0), id::FAMILIAR), 1);
        let mut g = ready(&piles, &[], &[id::PROCESSION, id::FAMILIAR], &[id::COPPER; 9]);
        g.play(id::PROCESSION);
        g.step(card(id::FAMILIAR));
        assert_eq!(g.size(Loc::Discard(P0)), 0);
        let mut g = ready(&piles, &[], &[id::PROCESSION, id::ENGINEER], &[id::COPPER; 9]);
        let trash = g.count(Loc::Trash, id::ENGINEER);
        g.play(id::PROCESSION);
        g.step(card(id::ENGINEER));
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::ENGINEER)) {
            let c = if g.legal().contains(&card(id::VILLAGE)) { card(id::VILLAGE) } else { Choice::Stop };
            g.step(if g.legal().contains(&c) { c } else { g.legal()[0] });
        }
        let gained: u16 = g.size(Loc::Discard(P0));
        assert!(g.count(Loc::Trash, id::ENGINEER) > trash);
        assert_eq!(gained, u16::from(g.count(Loc::Discard(P0), id::VILLAGE)), "no card for the Debt cost");
    }

    /// In a possessed turn the trashed card comes back at the end and the possessor gains.
    #[test]
    fn in_a_possessed_turn_the_card_is_kept_and_the_possessor_gains() {
        let mut g = possessed(&["Procession", "Smithy", "Laboratory"], &[id::PROCESSION, id::SMITHY], &[id::COPPER; 9]);
        let trash = g.count(Loc::Trash, id::SMITHY);
        g.play(id::PROCESSION);
        g.step(card(id::SMITHY));
        assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::LABORATORY)), [1, 0]);
        assert_eq!((g.count(Loc::Trash, id::SMITHY), g.count(Loc::InPlay(P1), id::SMITHY)), (trash, 0));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P1), id::SMITHY), 1);
    }

    /// A Carriage may be called after each of the two plays; the card is trashed after them all.
    #[test]
    fn a_carriage_is_called_after_each_play_before_the_trash() {
        let piles = ["Procession", "Village", "Royal Carriage", "Smithy"];
        let mut g = ready(&piles, &[], &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::PROCESSION, id::VILLAGE], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        let trash = g.count(Loc::Trash, id::VILLAGE);
        g.play(id::PROCESSION);
        g.step(card(id::VILLAGE));
        g.call_carriage();
        g.step(Choice::Stop);
        assert_eq!((g.played(id::VILLAGE), g.count(Loc::Trash, id::VILLAGE)), (3, trash));
        g.call_carriage();
        assert_eq!((g.played(id::VILLAGE), g.count(Loc::Trash, id::VILLAGE), g.actions()), (4, trash + 1, 8));
    }

    /// Played by a Command card and under Throne Room.
    #[test]
    fn a_command_card_and_a_throne_room_play_it() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS, id::ESTATE, id::THRONE_ROOM] {
            let piles = ["Procession", "Overlord", "Band of Misfits", "Throne Room", "Smithy", "Laboratory", "Village"];
            let mut g = ready(&piles, &["Inheritance"], &[], &[]);
            g.set_heir(P0, id::PROCESSION);
            g.arrange(P0, &[by, id::SMITHY, id::VILLAGE], &[id::COPPER; 12], &[], &[]);
            let hand = [by, id::SMITHY, id::PROCESSION, id::VILLAGE];
            if by == id::THRONE_ROOM {
                g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
            }
            g.action_phase();
            let trash = g.count(Loc::Trash, id::SMITHY);
            let supply = g.count(Loc::Supply, id::PROCESSION);
            g.play(by);
            if by != id::ESTATE {
                g.step(card(id::PROCESSION));
            }
            g.step(card(id::SMITHY));
            while !g.legal().contains(&card(id::LABORATORY)) && g.count(Loc::Discard(P0), id::LABORATORY) == 0 {
                panic!("{} {:?} {:?}", by.name(), g.asks(), g.legal());
            }
            if g.legal().contains(&card(id::LABORATORY)) {
                g.step(card(id::LABORATORY));
            }
            assert_eq!(g.count(Loc::Trash, id::SMITHY), trash + 1, "{}", by.name());
            assert_eq!(g.count(Loc::Supply, id::PROCESSION), supply, "{}", by.name());
            if by == id::THRONE_ROOM {
                assert_eq!(offered(&g.legal()), [None, Some("Village")]);
            }
        }
    }

    /// An inherited Estate is an Action: played twice, trashed, and a three gained.
    #[test]
    fn an_inherited_estate_is_trashed_for_a_three() {
        let mut g = ready(&["Procession", "Smithy", "Village", "Moat"], &["Inheritance"], &[], &[]);
        g.set_heir(P0, id::SMITHY);
        g.arrange(P0, &[id::PROCESSION, id::ESTATE], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        let trash = g.count(Loc::Trash, id::ESTATE);
        g.play(id::PROCESSION);
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Trash, id::ESTATE)), (6, trash + 1));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
    }

    /// A card that plays a Duration again and is not in play at the end of the turn: the effects of
    /// the plays it gave again are lost, and one Caravan draws one card, not two (seaside.md,
    /// the February 2025 errata).
    #[test]
    fn a_trashed_throne_room_keeps_no_second_play_of_a_duration() {
        let mut hands = Vec::new();
        for by in [id::THRONE_ROOM, id::CROWN, id::SPECIALIST, id::KINGS_COURT] {
            let piles = ["Procession", "Caravan", "Village", "Laboratory", by.name()];
            let hand = [id::PROCESSION, by, id::CARAVAN];
            let mut g = ready(&piles, &[], &hand, &[id::COPPER; 30]);
            let trash = g.count(Loc::Trash, by);
            g.play(id::PROCESSION);
            g.step(card(by));
            g.step(card(id::CARAVAN));
            if by == id::SPECIALIST {
                let again = choice(&g, |h| h.played(id::CARAVAN) == 2);
                g.step(again);
            }
            while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_))) {
                g.step(*g.legal().last().expect("a choice"));
            }
            assert_eq!(g.count(Loc::Trash, by), trash + 1, "{}", by.name());
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::CARAVAN), 1, "{}", by.name());
            g.next_turn();
            assert_eq!(g.turn().0, P0);
            hands.push((by.name(), g.size(Loc::Hand(P0))));
        }
        assert_eq!(hands, ["Throne Room", "Crown", "Specialist", "King's Court"].map(|by| (by, 6)));
    }
}

mod replayers_that_leave {
    use super::*;

    /// The same with a Treasure Duration: the Specialist that played an Astrolabe twice is trashed by a
    /// Procession, or goes back to its pile by a Way in its second play. The turn after gets the
    /// coin and the Buy of one play.
    #[test]
    fn a_replayer_that_left_play_keeps_no_second_play_of_a_treasure_duration() {
        let mut next = Vec::new();
        for by in [id::PROCESSION, id::THRONE_ROOM] {
            let ways: &[&str] = if by == id::PROCESSION { &[] } else { &["Way of the Horse"] };
            let piles = [by.name(), "Specialist", "Astrolabe"];
            let hand = [by, id::SPECIALIST, id::ASTROLABE];
            let mut g = ready(&piles, ways, &hand, &[id::COPPER; 30]);
            let own = |g: &mut Game| {
                if !ways.is_empty() {
                    g.step(Choice::Stop);
                }
            };
            g.play(by);
            own(&mut g);
            g.step(card(id::SPECIALIST));
            own(&mut g);
            g.step(card(id::ASTROLABE));
            let again = choice(&g, |h| h.played(id::ASTROLABE) == 2);
            g.step(again);
            if by == id::THRONE_ROOM {
                g.step(HORSE);
            }
            assert_eq!(g.count(Loc::InPlay(P0), id::SPECIALIST), 0, "{}", by.name());
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::ASTROLABE), 1);
            g.next_turn();
            assert_eq!(g.turn().0, P0);
            next.push((by.name(), g.coins(), g.buys()));
        }
        assert_eq!(next, [("Procession", 1, 2), ("Throne Room", 1, 2)]);
    }

    /// In the Buy phase: a Crown played twice, by its instructions and then by the Way.
    #[test]
    fn a_crown_sent_back_keeps_no_second_play_of_an_astrolabe() {
        let hand = [id::CROWN, id::CROWN, id::ASTROLABE];
        let mut g = ready(&["Crown", "Astrolabe"], &["Way of the Horse"], &hand, &[id::COPPER; 30]);
        g.step(Choice::Stop);
        g.play(id::CROWN);
        g.step(Choice::Stop);
        g.step(card(id::CROWN));
        g.step(Choice::Stop);
        g.step(card(id::ASTROLABE));
        g.step(HORSE);
        assert_eq!([id::CROWN, id::ASTROLABE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, 1, 2));
    }

    /// The place of the trashed card is free: a card played there after it is discarded as any other.
    #[test]
    fn a_card_played_after_the_trash_does_not_stay_with_the_duration() {
        let piles = ["Procession", "Throne Room", "Caravan", "Laboratory", "Smithy"];
        let hand = [id::PROCESSION, id::THRONE_ROOM, id::CARAVAN, id::SMITHY];
        let mut g = ready(&piles, &[], &hand, &[id::COPPER; 30]);
        g.play(id::PROCESSION);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::CARAVAN));
        g.step(Choice::Stop);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
        g.play(id::SMITHY);
        g.next_turn();
        assert_eq!([id::SMITHY, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [0, 1]);
    }
}

/// What a card in play repeated is lost when it is not in play as the turn ends; the first plays, and
/// what other cards repeated, stay (`docs/rules/cards/seaside.md`, 場を離れた Duration).
mod what_a_card_that_left_had_repeated {
    use super::*;

    /// Answers a card's question with its last choice until the turn asks, then goes to P0's next turn.
    fn to_next(g: &mut Game) {
        while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_))) {
            g.step(*g.legal().last().expect("a choice"));
        }
        g.next_turn();
        assert_eq!(g.turn().0, P1);
        g.next_turn();
        g.until(P0, Phase::Treasure);
    }

    /// Two Throne Rooms, the inner one trashed: of its two plays each gave a Caravan two, and each keeps one.
    #[test]
    fn the_middle_one_takes_with_it_what_it_repeated_in_all_its_plays() {
        let piles = ["Procession", "Throne Room", "Caravan", "Laboratory"];
        let hand = [id::PROCESSION, id::THRONE_ROOM, id::CARAVAN, id::CARAVAN];
        let mut g = ready(&piles, &[], &hand, &[id::COPPER; 30]);
        g.play(id::PROCESSION);
        for c in [id::THRONE_ROOM, id::CARAVAN, id::CARAVAN] {
            g.step(card(c));
        }
        assert_eq!(g.count(Loc::Trash, id::THRONE_ROOM), 1);
        to_next(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::CARAVAN)), (7, 2));
    }

    /// The outer one trashed: it repeated the Crown and no Caravan, so nothing is lost. A Throne Room
    /// in its place would be discarded in Clean-up with the same outcome.
    #[test]
    fn the_outer_one_takes_nothing_with_it() {
        let piles = ["Procession", "Throne Room", "Crown", "Caravan", "Laboratory"];
        let hand = [id::PROCESSION, id::THRONE_ROOM, id::CROWN, id::CARAVAN, id::CARAVAN, id::CARAVAN];
        for by in [id::PROCESSION, id::THRONE_ROOM] {
            let mut g = ready(&piles, &[], &hand, &[id::COPPER; 30]);
            g.play(by);
            if by == id::PROCESSION {
                g.step(card(id::THRONE_ROOM));
                for c in [id::CROWN, id::CARAVAN, id::CARAVAN] {
                    g.step(card(c));
                }
                while g.count(Loc::Trash, id::THRONE_ROOM) == 0 {
                    g.step(Choice::Stop);
                }
            } else {
                for c in [id::CROWN, id::CARAVAN, id::CARAVAN] {
                    g.step(card(c));
                }
            }
            to_next(&mut g);
            assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::CARAVAN)), (9, 2), "{}", by.name());
        }
    }

    /// The card that the lost play of a Haven set aside stays aside, and the other one comes back:
    /// whichever of the two it was, and whatever the owner would choose.
    #[test]
    fn a_haven_gives_back_the_card_of_the_play_that_stands() {
        for (first, second) in [(id::GOLD, id::DUCHY), (id::DUCHY, id::GOLD)] {
            let hand = [id::PROCESSION, id::THRONE_ROOM, id::HAVEN, id::GOLD, id::DUCHY];
            let mut g = ready(&["Procession", "Throne Room", "Haven", "Laboratory"], &[], &hand, &[id::COPPER; 30]);
            g.play(id::PROCESSION);
            for c in [id::THRONE_ROOM, id::HAVEN, first, second] {
                g.step(card(c));
            }
            g.step(Choice::Stop);
            assert_eq!(g.count(Loc::Trash, id::THRONE_ROOM), 1);
            assert_eq!(g.size(Loc::Waiting(Group::haven(P0))), 2, "until the turn ends nothing has happened");
            to_next(&mut g);
            assert_eq!([first, second].map(|c| g.count(Loc::Hand(P0), c)), [1, 0]);
            assert_eq!((g.size(Loc::Waiting(Group::haven(P0))), g.count(Loc::Stranded(P0), second)), (0, 1));
        }
    }

    /// The other player sees two cards go aside and one of them come back, and not which play set which
    /// aside; what they imagine is a game in which one stays.
    #[test]
    fn the_other_player_does_not_learn_which_play_set_which_card_aside() {
        let game = |first, second| {
            let hand = [id::PROCESSION, id::THRONE_ROOM, id::HAVEN, id::GOLD, id::DUCHY];
            let mut g = ready(&["Procession", "Throne Room", "Haven", "Laboratory"], &[], &hand, &[id::COPPER; 30]);
            g.play(id::PROCESSION);
            for c in [id::THRONE_ROOM, id::HAVEN, first, second] {
                g.step(card(c));
            }
            g
        };
        let (a, mut b) = (game(id::GOLD, id::DUCHY), game(id::DUCHY, id::GOLD));
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        assert_ne!(a.s.observe(P0), b.s.observe(P0), "their owner knows");
        let seen = b.s.observe(P1);
        for _ in 0..20 {
            let sample = seen.determinize(&mut b.rng);
            assert_eq!(sample.observe(P1), seen);
            let mut g = Game { s: sample, ..b };
            g.next_turn();
            assert_eq!((g.size(Loc::Waiting(Group::haven(P0))), g.size(Loc::Stranded(P0))), (1, 1));
        }
    }

    /// The same for a play that keeps a group of its own.
    #[test]
    fn a_gear_gives_back_the_group_of_the_play_that_stands() {
        let hand = [id::PROCESSION, id::THRONE_ROOM, id::GEAR, id::GOLD, id::GOLD, id::DUCHY, id::DUCHY];
        let mut g = ready(&["Procession", "Throne Room", "Gear", "Laboratory"], &[], &hand, &[id::COPPER; 30]);
        g.play(id::PROCESSION);
        for c in [id::THRONE_ROOM, id::GEAR, id::GOLD, id::GOLD, id::DUCHY, id::DUCHY] {
            g.step(card(c));
        }
        to_next(&mut g);
        assert_eq!([id::GOLD, id::DUCHY].map(|c| g.count(Loc::Hand(P0), c)), [2, 0]);
        assert_eq!(g.count(Loc::Stranded(P0), id::DUCHY), 2);
    }

    /// Until their player's next turn: of a Swamp Hag's two Curses for each purchase one is left.
    #[test]
    fn a_swamp_hag_curses_once() {
        for by in [id::PROCESSION, id::THRONE_ROOM] {
            let hand = [by, id::THRONE_ROOM, id::SWAMP_HAG];
            let mut g = ready(&["Procession", "Throne Room", "Swamp Hag", "Laboratory"], &[], &hand, &[id::COPPER; 30]);
            g.play(by);
            for c in [id::THRONE_ROOM, id::SWAMP_HAG] {
                g.step(card(c));
            }
            while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_))) {
                g.step(*g.legal().last().expect("a choice"));
            }
            g.next_turn();
            g.until(P1, Phase::Buy);
            g.step(card(id::COPPER));
            assert_eq!(curses(&g, P1), if by == id::PROCESSION { 1 } else { 2 }, "{}", by.name());
        }
    }

    /// A Caravan whose first play used a Way and whose second is lost has nothing to come: it is
    /// discarded in this turn's Clean-up (Q-0580).
    #[test]
    fn a_duration_with_nothing_left_is_discarded_at_once() {
        for by in [id::PROCESSION, id::THRONE_ROOM] {
            let piles = ["Procession", "Throne Room", "Caravan", "Laboratory"];
            let mut g = ready(&piles, &["Way of the Ox"], &[by, id::THRONE_ROOM, id::CARAVAN], &[id::COPPER; 30]);
            g.play(by);
            g.step(Choice::Stop);
            g.step(card(id::THRONE_ROOM));
            g.step(Choice::Stop);
            g.step(card(id::CARAVAN));
            g.step(card(id::WAY_OF_THE_OX));
            g.step(Choice::Stop);
            while g.asks().is_some_and(|a| matches!(a.1, Asker::Card(_)) || a.2 == 2) {
                g.step(Choice::Stop);
            }
            g.next_turn();
            let stays = u8::from(by == id::THRONE_ROOM);
            assert_eq!(g.count(Loc::InPlay(P0), id::CARAVAN), stays, "{}", by.name());
            g.next_turn();
            assert_eq!(g.size(Loc::Hand(P0)), 5 + u16::from(stays), "{}", by.name());
        }
    }

    /// A Crypt takes a King's Cache, a Crown or a Tiara out of play at Night: the second and third plays of an
    /// Astrolabe go with it.
    #[test]
    fn a_crypt_takes_the_repeats_of_the_treasure_it_takes() {
        for by in [id::KINGS_CACHE, id::CROWN, id::TIARA] {
            for taken in [true, false] {
                let mut g = ready(
                    &["Crypt", "Astrolabe", "King's Cache", "Crown", "Tiara"],
                    &[],
                    &[id::CRYPT, by, id::ASTROLABE],
                    &[id::COPPER; 30],
                );
                g.until(P0, Phase::Treasure);
                g.play(by);
                g.step(card(id::ASTROLABE));
                g.until(P0, Phase::Night);
                g.play(id::CRYPT);
                g.step(if taken { card(by) } else { Choice::Stop });
                for p in [P0, P1] {
                    while g.turn().0 == p {
                        g.next_turn();
                    }
                }
                while g.s.turn.phase == Phase::Start {
                    g.step(g.legal()[0]);
                }
                g.until(P0, Phase::Treasure);
                let times = if taken {
                    1
                } else if by != id::KINGS_CACHE {
                    2
                } else {
                    3
                };
                assert_eq!((g.coins(), g.buys()), (times, 1 + times as u8), "{} {taken}", by.name());
            }
        }
    }

    /// Cards of P0 in play go to the trash in one move, as an effect of a gain may have it.
    fn trash_from_play(g: &mut Game, cards: &[CardId]) {
        for &c in cards {
            let k = g.slot(c);
            g.s.zones.select(Loc::InPlay(P0), k);
        }
        g.run_steps(&[crate::turn::Step::TrashSelected { from: Loc::InPlay(P0) }]);
        assert!(cards.iter().all(|&c| g.count(Loc::InPlay(P0), c) == 0), "{cards:?}");
    }

    /// A King's Cache trashed out of play together with other Treasures, in its player's turn or in the
    /// other player's: one play of its Astrolabe is left. Trashed without it, the others take nothing.
    #[test]
    fn a_king_s_cache_trashed_among_others_leaves_one_play_of_its_treasure() {
        for theirs in [false, true] {
            for (gone, times) in [(&[id::KINGS_CACHE, id::GOLD, id::COPPER][..], 1), (&[id::GOLD, id::COPPER], 3)] {
                if theirs && times == 3 {
                    continue; // The Gold and the Copper have left play in Clean-up.
                }
                let hand = [id::KINGS_CACHE, id::ASTROLABE, id::GOLD, id::COPPER];
                let mut g = ready(&["King's Cache", "Astrolabe"], &[], &hand, &[id::COPPER; 30]);
                g.until(P0, Phase::Treasure);
                g.play(id::KINGS_CACHE);
                g.step(card(id::ASTROLABE));
                g.play(id::GOLD);
                g.play(id::COPPER);
                g.until(P0, Phase::Buy);
                if theirs {
                    g.next_turn();
                    g.until(P1, Phase::Buy);
                    trash_from_play(&mut g, &gone[..1]);
                } else {
                    trash_from_play(&mut g, gone);
                    g.next_turn();
                }
                g.next_turn();
                assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, times, 1 + times as u8), "{theirs} {gone:?}");
                assert_eq!(g.count(Loc::InPlay(P0), id::ASTROLABE), 1);
            }
        }
    }

    /// In the other player's turn a Crown goes that had repeated a Haven: its second card stays aside.
    #[test]
    fn a_crown_trashed_in_the_other_player_s_turn_leaves_the_haven_its_first_card() {
        for (first, second) in [(id::GOLD, id::DUCHY), (id::DUCHY, id::GOLD)] {
            let hand = [id::CROWN, id::HAVEN, id::GOLD, id::DUCHY];
            let mut g = ready(&["Crown", "Haven"], &[], &hand, &[id::COPPER; 30]);
            g.play(id::CROWN);
            for c in [id::HAVEN, first, second] {
                g.step(card(c));
            }
            g.next_turn();
            g.until(P1, Phase::Buy);
            trash_from_play(&mut g, &[id::CROWN]);
            g.next_turn();
            assert_eq!(g.turn().0, P0);
            assert_eq!([first, second].map(|c| g.count(Loc::Hand(P0), c)), [1, 0]);
            assert_eq!(g.count(Loc::Stranded(P0), second), 1);
        }
    }
}

mod crown {
    use super::*;

    const PILES: [&str; 8] =
        ["Crown", "Smithy", "Village", "Throne Room", "Astrolabe", "Caravan", "Vassal", "Royal Carriage"];

    #[test]
    fn the_phase_says_which_cards_it_offers() {
        let hand = [id::CROWN, id::CROWN, id::SMITHY, id::GOLD, id::ESTATE];
        let mut g = ready(&PILES, &[], &hand, &[id::COPPER; 9]);
        let mut a = g;
        a.play(id::CROWN);
        let mut names: Vec<_> = offered(&a.legal());
        names.sort_unstable();
        assert_eq!(names, [None, Some("Crown"), Some("Smithy")]);
        a.step(card(id::SMITHY));
        assert_eq!((a.played(id::SMITHY), a.actions(), a.size(Loc::Hand(P0))), (2, 0, 9));
        g.step(Choice::Stop);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
        g.play(id::CROWN);
        let mut names: Vec<_> = offered(&g.legal());
        names.sort_unstable();
        assert_eq!(names, [None, Some("Crown"), Some("Gold")]);
        g.step(card(id::GOLD));
        assert_eq!((g.coins(), g.played(id::GOLD), g.actions()), (6, 2, 1));
    }

    #[test]
    fn on_itself_it_plays_two_cards_twice_in_either_phase() {
        let hand = [id::CROWN, id::CROWN, id::GOLD, id::SILVER, id::VILLAGE, id::SMITHY];
        let mut g = ready(&PILES, &[], &hand, &[id::COPPER; 12]);
        let mut a = g;
        a.play(id::CROWN);
        for c in [id::CROWN, id::VILLAGE, id::SMITHY] {
            a.step(card(c));
        }
        assert_eq!([id::CROWN, id::VILLAGE, id::SMITHY].map(|c| a.played(c)), [3, 2, 2]);
        g.step(Choice::Stop);
        g.play(id::CROWN);
        for c in [id::CROWN, id::GOLD, id::SILVER] {
            g.step(card(c));
        }
        assert_eq!([id::CROWN, id::GOLD, id::SILVER].map(|c| g.played(c)), [3, 2, 2]);
        assert_eq!((g.coins(), g.actions()), (10, 1));
    }

    #[test]
    fn with_nothing_of_the_phase_it_does_nothing() {
        let mut g = ready(&PILES, &[], &[id::CROWN, id::GOLD], &[id::COPPER; 5]);
        g.play(id::CROWN);
        assert_eq!((g.asks(), g.coins()), (Some((P0, Asker::Turn(Phase::Treasure), 0)), 0));
        let mut g = ready(&PILES, &[], &[id::CROWN, id::SMITHY], &[id::COPPER; 5]);
        g.step(Choice::Stop);
        g.play(id::CROWN);
        assert_eq!((g.played(id::SMITHY), g.count(Loc::Hand(P0), id::SMITHY)), (0, 1));
    }

    /// Played by another card, the phase still says: a Vassal and a Throne Room in the Action
    /// phase, a Crystal Ball in the Buy phase, a Specialist in the Action phase.
    #[test]
    fn the_phase_says_it_whatever_card_plays_it() {
        let mut g = ready(&PILES, &[], &[id::VASSAL, id::SMITHY, id::GOLD], &[id::CROWN, id::COPPER, id::COPPER]);
        g.play(id::VASSAL);
        g.step(card(id::CROWN));
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")]);
        let piles = ["Crown", "Crystal Ball", "Smithy", "Specialist"];
        let mut g = ready(&piles, &[], &[id::CRYSTAL_BALL, id::SMITHY, id::GOLD], &[id::CROWN, id::COPPER]);
        g.step(Choice::Stop);
        g.play(id::CRYSTAL_BALL);
        let play = choice(&g, |h| h.played(id::CROWN) == 1);
        g.step(play);
        assert_eq!(offered(&g.legal()), [None, Some("Gold")]);
        let mut g = ready(&piles, &[], &[id::SPECIALIST, id::CROWN, id::SMITHY, id::GOLD], &[id::COPPER; 8]);
        g.play(id::SPECIALIST);
        g.step(card(id::CROWN));
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")]);
    }

    /// A Duration played twice keeps the Crown in play as long.
    #[test]
    fn it_stays_with_the_duration_it_played() {
        for (c, treasure) in [(id::CARAVAN, false), (id::ASTROLABE, true)] {
            let mut g = ready(&PILES, &[], &[id::CROWN, c], &[id::COPPER; 30]);
            if treasure {
                g.step(Choice::Stop);
            }
            g.play(id::CROWN);
            g.step(card(c));
            g.next_turn();
            assert_eq!([id::CROWN, c].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
            g.next_turn();
            let next = (g.size(Loc::Hand(P0)), g.coins(), g.buys());
            assert_eq!(next, if treasure { (5, 2, 3) } else { (7, 0, 1) }, "{}", c.name());
            g.next_turn();
            assert_eq!([id::CROWN, c].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        }
    }

    /// The Carriage plays it again in the Action phase, and in the Buy phase too, where it is an
    /// Action card played all the same.
    #[test]
    fn a_carriage_plays_it_again_in_either_phase() {
        for buy in [false, true] {
            let mut g = ready(&PILES, &[], &[], &[]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.arrange(P0, &[id::CROWN, id::SMITHY, id::GOLD, id::SILVER], &[id::COPPER; 9], &[], &[]);
            g.action_phase();
            if buy {
                g.step(Choice::Stop);
            }
            g.play(id::CROWN);
            g.step(Choice::Stop);
            g.call_carriage();
            let names = offered(&g.legal());
            assert_eq!(names.contains(&Some("Gold")), buy, "{names:?}");
            assert_eq!(names.contains(&Some("Smithy")), !buy, "{names:?}");
        }
    }

    /// Way and Enchantress reach a Crown of the Buy phase.
    #[test]
    fn a_way_and_the_enchantress_reach_it_in_the_buy_phase() {
        let piles = ["Crown", "Smithy", "Village"];
        let mut g = ready(&piles, &["Way of the Horse"], &[id::CROWN, id::GOLD], &[id::COPPER; 9]);
        let pile = g.count(Loc::Supply, id::CROWN);
        g.step(Choice::Stop);
        g.play(id::CROWN);
        assert_eq!(g.legal(), vec![Choice::Stop, HORSE]);
        g.step(HORSE);
        assert_eq!((g.count(Loc::Supply, id::CROWN), g.size(Loc::Hand(P0)), g.coins()), (pile + 1, 3, 0));
        let mut g = ready(&["Crown", "Enchantress"], &[], &[id::ENCHANTRESS], &[id::COPPER; 12]);
        g.play(id::ENCHANTRESS);
        g.next_turn();
        g.arrange(P1, &[id::CROWN, id::GOLD], &[id::SILVER; 3], &[], &[]);
        g.action_phase();
        g.step(Choice::Stop);
        g.play(id::CROWN);
        assert_eq!((g.played(id::GOLD), g.count(Loc::Hand(P1), id::SILVER)), (0, 1));
    }

    /// An Overlord may play it where it lies, in the Action phase only as an Action.
    #[test]
    fn an_overlord_plays_it() {
        let piles = ["Crown", "Overlord", "Smithy", "Caravan"];
        let mut g = ready(&piles, &[], &[id::OVERLORD, id::CARAVAN, id::GOLD], &[id::COPPER; 30]);
        g.play(id::OVERLORD);
        g.step(card(id::CROWN));
        assert_eq!(offered(&g.legal()), [None, Some("Caravan")]);
        g.step(card(id::CARAVAN));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::OVERLORD), 0, "it did not play the Caravan itself");
        g.next_turn();
        // The Crown is not in play, so what its second play leaves for a later turn is lost (Q-0020).
        assert_eq!(g.size(Loc::Hand(P0)), 6);
    }

    /// The mode that plays every safe Treasure leaves it in hand.
    #[test]
    fn play_all_leaves_it() {
        let hand = [id::CROWN, id::GOLD, id::SILVER, id::CRYSTAL_BALL];
        let mut g = ready(&["Crown", "Crystal Ball"], &[], &hand, &[id::COPPER; 3]);
        g.step(Choice::Stop);
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::Hand(P0), id::CROWN), g.count(Loc::Hand(P0), id::CRYSTAL_BALL), g.coins()), (1, 1, 5));
    }
}

mod crystal_ball {
    use super::*;

    const PILES: [&str; 8] =
        ["Crystal Ball", "Smithy", "Village", "Caravan", "Ratcatcher", "Tunnel", "Market Square", "Rats"];

    fn turned(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = ready(piles, &[], &[&[id::CRYSTAL_BALL], hand].concat(), top);
        while g.asks().map(|a| a.1) != Some(Asker::Turn(Phase::Treasure)) {
            g.step(Choice::Stop);
        }
        g.play(id::CRYSTAL_BALL);
        g
    }

    /// Four ways for a card that may be played, three for one that may not.
    #[test]
    fn it_leaves_trashes_discards_or_plays_the_top_card() {
        for (c, play) in [(id::SILVER, true), (id::SMITHY, true), (id::ESTATE, false), (id::CURSE, false)] {
            let g = turned(&PILES, &[], &[c, id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
            assert_eq!((g.coins(), g.legal().len()), (1, 3 + usize::from(play)), "{}", c.name());
            let (trash, coins) = (g.count(Loc::Trash, c), g.coins());
            let mut left = g;
            left.step(Choice::Stop);
            assert_eq!((left.size(Loc::Deck(P0)), left.size(Loc::Discard(P0))), (5, 0));
            let mut t = g;
            t.step(choice(&g, |h| h.count(Loc::Trash, c) == trash + 1));
            assert_eq!((t.size(Loc::Deck(P0)), t.coins()), (4, coins));
            let mut d = g;
            d.step(choice(&g, |h| h.count(Loc::Discard(P0), c) == 1));
            assert_eq!((d.size(Loc::Deck(P0)), d.coins()), (4, coins));
            if play {
                let mut p = g;
                p.step(choice(&g, |h| h.count(Loc::InPlay(P0), c) == 1));
                assert_eq!(p.played(c), 1);
                assert_eq!((p.coins(), p.size(Loc::Hand(P0))), if c == id::SILVER { (3, 0) } else { (1, 3) });
            }
        }
    }

    #[test]
    fn it_shuffles_an_empty_deck_and_finds_nothing_in_none() {
        let mut g = ready(&PILES, &[], &[], &[]);
        g.arrange(P0, &[id::CRYSTAL_BALL], &[], &[], &[id::SMITHY]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::CRYSTAL_BALL);
        assert_eq!((g.legal().len(), g.coins()), (4, 1));
        let mut g = ready(&PILES, &[], &[id::CRYSTAL_BALL], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::CRYSTAL_BALL);
        assert_eq!((g.coins(), g.past_actions()), (1, true));
    }

    /// A Village played in the Buy phase brings no Action phase back; the Treasure drawn may be
    /// played.
    #[test]
    fn actions_in_the_buy_phase_play_no_action_card() {
        let mut g = turned(&PILES, &[id::SMITHY], &[id::VILLAGE, id::GOLD, id::COPPER]);
        let play = choice(&g, |h| h.played(id::VILLAGE) == 1);
        g.step(play);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
        assert!(g.legal().contains(&card(id::GOLD)) && !g.legal().contains(&card(id::SMITHY)), "{:?}", g.legal());
    }

    /// One play of a Duration keeps the Duration alone.
    #[test]
    fn it_does_not_stay_with_a_duration() {
        let mut g = turned(&PILES, &[], &[&[id::CARAVAN][..], &[id::COPPER; 20]].concat());
        let play = choice(&g, |h| h.played(id::CARAVAN) == 1);
        g.step(play);
        g.next_turn();
        assert_eq!([id::CRYSTAL_BALL, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [0, 1]);
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 6);
    }

    #[test]
    fn a_card_that_moves_itself_goes_where_it_says() {
        let mut g = turned(&PILES, &[], &[id::RATCATCHER, id::COPPER, id::COPPER]);
        let play = choice(&g, |h| h.played(id::RATCATCHER) == 1);
        g.step(play);
        assert_eq!((g.count(Loc::Tavern(P0), id::RATCATCHER), g.size(Loc::Hand(P0))), (1, 1));
    }

    /// The discard and the trash open their windows, and the Rats' draw takes the card below.
    #[test]
    fn its_discard_and_its_trash_are_answered() {
        let g = turned(&PILES, &[], &[id::TUNNEL, id::COPPER]);
        let mut d = g;
        d.step(choice(&g, |h| h.count(Loc::Discard(P0), id::TUNNEL) == 1));
        assert!(d.asks().is_some_and(|a| a.2 == 1), "{:?}", d.asks());
        d.step(card(id::TUNNEL));
        assert_eq!(d.count(Loc::Discard(P0), id::GOLD), 1);
        let mut g = turned(&PILES, &[id::MARKET_SQUARE], &[id::RATS, id::SILVER, id::COPPER]);
        let trash = g.count(Loc::Trash, id::RATS);
        let t = choice(&g, |h| h.legal().contains(&card(id::MARKET_SQUARE)) || h.count(Loc::Trash, id::RATS) > trash);
        g.step(t);
        g.step(card(id::MARKET_SQUARE));
        while g.asks().is_some_and(|a| a.2 == 1) {
            g.step(g.legal()[0]);
        }
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Hand(P0), id::SILVER)), (1, 1));
    }

    /// Only its owner knows the card it looked at; once it is trashed, discarded or played both do.
    #[test]
    fn the_other_player_does_not_see_the_card_looked_at() {
        let two = worlds(&PILES, id::SMITHY, id::VILLAGE, |g, x, y| {
            g.arrange(P0, &[id::CRYSTAL_BALL], &[x, id::COPPER, id::COPPER], &[y, id::COPPER, id::COPPER], &[]);
            g.action_phase();
        });
        let mut a = two[0];
        a.until(P0, Phase::Treasure);
        a.play(id::CRYSTAL_BALL);
        assert_eq!(
            (a.seen(P1, Loc::Deck(P0), id::SMITHY), a.asks().map(|a| a.1)),
            (0, Some(Asker::Card(id::CRYSTAL_BALL)))
        );
        let start: &[Choice] = if two[0].asks().map(|a| a.1) == Some(Asker::Turn(Phase::Action)) {
            &[Choice::Stop, Choice::Card(id::CRYSTAL_BALL), Choice::Stop]
        } else {
            &[Choice::Card(id::CRYSTAL_BALL), Choice::Stop]
        };
        unseen(P1, two, start);
    }

    /// An Estate is an Action under Inheritance, a Night card is neither Action nor Treasure, and
    /// one that is an Action too may be played.
    #[test]
    fn the_types_of_the_moment_say_what_it_plays() {
        let mut g = ready(&["Crystal Ball", "Smithy", "Den of Sin", "Werewolf"], &["Inheritance"], &[], &[]);
        g.set_heir(P0, id::SMITHY);
        for (c, n) in [(id::ESTATE, 4), (id::DEN_OF_SIN, 3), (id::WEREWOLF, 4)] {
            g.arrange(P0, &[id::CRYSTAL_BALL], &[c, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
            let mut h = g;
            h.action_phase();
            h.until(P0, Phase::Treasure);
            h.play(id::CRYSTAL_BALL);
            assert_eq!(h.legal().len(), n, "{}", c.name());
            if n == 4 {
                let play = choice(&h, |x| x.size(Loc::Hand(P0)) == 3);
                h.step(play);
            }
        }
    }

    /// In a possessed turn the possessor decides and sees the card; a trashed one comes back.
    #[test]
    fn in_a_possessed_turn_the_possessor_sees_it() {
        let top = [id::SMITHY, id::COPPER, id::COPPER];
        let mut g = possessed(&["Crystal Ball", "Smithy"], &[id::CRYSTAL_BALL], &top);
        g.until(P1, Phase::Treasure);
        g.play(id::CRYSTAL_BALL);
        assert_eq!(
            (g.actor(), g.seen(P0, Loc::Deck(P1), id::SMITHY).max(g.seen(P0, Loc::DeckTop(P1, 1), id::SMITHY))),
            (Some(P0), 1)
        );
        let gone =
            choice(&g, |h| h.size(Loc::Deck(P1)) == 2 && h.size(Loc::Discard(P1)) == 0 && h.played(id::SMITHY) == 0);
        g.step(gone);
        g.next_turn();
        assert_eq!(g.size(Loc::Discard(P1)) + g.size(Loc::Deck(P1)) + g.size(Loc::Hand(P1)), 4);
    }

    /// Under a Crown it looks twice.
    #[test]
    fn a_crown_looks_twice() {
        let top = [id::SILVER, id::GOLD, id::COPPER];
        let mut g = ready(&["Crown", "Crystal Ball"], &[], &[id::CROWN, id::CRYSTAL_BALL], &top);
        g.step(Choice::Stop);
        g.play(id::CROWN);
        g.step(card(id::CRYSTAL_BALL));
        for c in [id::SILVER, id::GOLD] {
            let play = choice(&g, |h| h.played(c) == 1);
            g.step(play);
        }
        assert_eq!(g.coins(), 7);
    }
}

mod specialist {
    use super::*;

    const PILES: [&str; 8] =
        ["Specialist", "Smithy", "Village", "Caravan", "Ratcatcher", "Vassal", "Mining Village", "Royal Carriage"];

    fn again(g: &mut Game, c: CardId) {
        let n = g.played(c);
        let a = choice(g, |h| h.played(c) == n + 1);
        g.step(a);
    }

    fn copy(g: &mut Game, c: CardId) {
        let n = g.count(Loc::Discard(P0), c);
        let a = choice(g, |h| h.count(Loc::Discard(P0), c) == n + 1);
        g.step(a);
    }

    #[test]
    fn it_plays_an_action_or_a_treasure_then_again_or_a_copy() {
        for c in [id::SMITHY, id::GOLD] {
            let hand = [id::SPECIALIST, id::SMITHY, id::GOLD, id::ESTATE];
            let mut g = ready(&PILES, &[], &hand, &[id::COPPER; 9]);
            g.play(id::SPECIALIST);
            let mut names = offered(&g.legal());
            names.sort_unstable();
            assert_eq!(names, [None, Some("Gold"), Some("Smithy")]);
            let mut none = g;
            none.step(Choice::Stop);
            assert!(!matches!(none.asks(), Some((_, Asker::Card(_), _))), "no second choice without a play");
            g.step(card(c));
            assert_eq!((g.played(c), g.asks().map(|a| a.1)), (1, Some(Asker::Card(id::SPECIALIST))));
            assert_eq!(g.legal().len(), 2, "one of the two is required: {:?}", g.legal());
            let (mut a, mut b) = (g, g);
            again(&mut a, c);
            copy(&mut b, c);
            let seen = |g: &Game| (g.played(c), g.count(Loc::Discard(P0), c), g.coins(), g.size(Loc::Hand(P0)));
            assert_eq!(seen(&a), if c == id::SMITHY { (2, 0, 0, 8) } else { (2, 0, 6, 2) });
            assert_eq!(seen(&b), if c == id::SMITHY { (1, 1, 0, 5) } else { (1, 1, 3, 2) });
        }
    }

    /// The copy comes from the Supply: an empty pile gives none, and the choice stays.
    #[test]
    fn a_copy_that_is_not_in_the_supply_is_not_gained() {
        let mut g = ready(&PILES, &[], &[id::SPECIALIST, id::SMITHY], &[id::COPPER; 9]);
        let left = g.count(Loc::Supply, id::SMITHY);
        g.drain(id::SMITHY, left);
        g.play(id::SPECIALIST);
        g.step(card(id::SMITHY));
        assert_eq!(g.legal().len(), 2, "{:?}", g.legal());
        let a = choice(&g, |h| h.played(id::SMITHY) == 1);
        g.step(a);
        assert_eq!((g.size(Loc::Discard(P0)), g.played(id::SMITHY)), (0, 1));
    }

    /// A card that left play may be played again, and a copy of it gained.
    #[test]
    fn a_card_that_left_play_is_played_again_or_copied() {
        let mut g = ready(&PILES, &[], &[id::SPECIALIST, id::RATCATCHER], &[id::SILVER, id::GOLD, id::COPPER]);
        g.play(id::SPECIALIST);
        g.step(card(id::RATCATCHER));
        assert_eq!(g.count(Loc::Tavern(P0), id::RATCATCHER), 1);
        let (mut a, mut b) = (g, g);
        again(&mut a, id::RATCATCHER);
        assert_eq!((a.count(Loc::Hand(P0), id::GOLD), a.count(Loc::Tavern(P0), id::RATCATCHER)), (1, 1));
        copy(&mut b, id::RATCATCHER);
        assert_eq!((b.count(Loc::Hand(P0), id::GOLD), b.count(Loc::Tavern(P0), id::RATCATCHER)), (0, 1));
        // A Horse goes back to its own pile, which is not in the Supply.
        let mut g = ready(&["Specialist", "Supplies"], &[], &[id::SPECIALIST], &[id::COPPER; 9]);
        g.to_hand(P0, id::HORSE);
        g.action_phase();
        g.play(id::SPECIALIST);
        g.step(card(id::HORSE));
        let a = choice(&g, |h| h.played(id::HORSE) == 1);
        g.step(a);
        assert_eq!(g.count(Loc::Discard(P0), id::HORSE), 0);
    }

    /// It stays with a Duration it played twice, not with one it copied.
    #[test]
    fn it_stays_only_with_a_duration_played_twice() {
        for twice in [true, false] {
            let mut g = ready(&PILES, &[], &[id::SPECIALIST, id::CARAVAN], &[id::COPPER; 30]);
            g.play(id::SPECIALIST);
            g.step(card(id::CARAVAN));
            if twice {
                again(&mut g, id::CARAVAN)
            } else {
                copy(&mut g, id::CARAVAN)
            }
            g.next_turn();
            assert_eq!([id::SPECIALIST, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [u8::from(twice), 1]);
            g.next_turn();
            assert_eq!(g.size(Loc::Hand(P0)), 6 + u16::from(twice));
            g.next_turn();
            assert_eq!(g.size(Loc::InPlay(P0)), 0);
        }
    }

    /// The choice comes after the play with all it asks, a Carriage called for it included.
    #[test]
    fn the_choice_waits_for_the_whole_play() {
        let mut g = ready(&PILES, &[], &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(
            P0,
            &[id::SPECIALIST, id::VASSAL],
            &[id::SMITHY, id::COPPER, id::COPPER, id::COPPER, id::CURSE],
            &[],
            &[],
        );
        g.action_phase();
        g.play(id::SPECIALIST);
        g.step(card(id::VASSAL));
        g.step(card(id::SMITHY));
        g.step(Choice::Stop);
        assert_eq!(g.asks().map(|a| a.2), Some(1), "the Vassal's own window");
        g.call_carriage();
        assert_eq!((g.played(id::VASSAL), g.asks().map(|a| a.1)), (2, Some(Asker::Card(id::SPECIALIST))));
        copy(&mut g, id::VASSAL);
    }

    /// In a possessed turn the copy goes to the possessor.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_the_copy() {
        let mut g = possessed(&["Specialist", "Smithy"], &[id::SPECIALIST, id::SMITHY], &[id::COPPER; 9]);
        g.play(id::SPECIALIST);
        g.step(card(id::SMITHY));
        let c = choice(&g, |h| h.count(Loc::Discard(P0), id::SMITHY) == 1);
        g.step(c);
        assert_eq!(g.count(Loc::Discard(P1), id::SMITHY), 0);
    }

    /// On itself the inner card plays a card of its own each time.
    #[test]
    fn on_itself_and_under_a_throne_room() {
        let hand = [id::SPECIALIST, id::SPECIALIST, id::SMITHY, id::GOLD];
        let mut g = ready(&PILES, &[], &hand, &[id::COPPER; 12]);
        g.play(id::SPECIALIST);
        g.step(card(id::SPECIALIST));
        g.step(card(id::GOLD));
        copy(&mut g, id::GOLD);
        again(&mut g, id::SPECIALIST);
        g.step(card(id::SMITHY));
        again(&mut g, id::SMITHY);
        assert_eq!((g.played(id::SPECIALIST), g.played(id::SMITHY), g.coins()), (3, 2, 3));
        assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))), "{:?}", g.asks());
    }

    /// The Estate under Inheritance and the top of a pile of two names.
    #[test]
    fn a_copy_is_of_the_card_played() {
        let mut g = ready(&["Specialist", "Smithy"], &["Inheritance"], &[], &[]);
        g.set_heir(P0, id::SMITHY);
        g.arrange(P0, &[id::SPECIALIST, id::ESTATE], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.play(id::SPECIALIST);
        g.step(card(id::ESTATE));
        copy(&mut g, id::ESTATE);
        assert_eq!((g.count(Loc::Discard(P0), id::SMITHY), g.size(Loc::Hand(P0))), (0, 3));
        for top in [id::SETTLERS, id::BUSTLING_VILLAGE] {
            let mut g = ready(&["Specialist", "Settlers", "Smithy"], &[], &[], &[]);
            g.arrange(P0, &[id::SPECIALIST, id::BUSTLING_VILLAGE], &[id::COPPER; 9], &[], &[]);
            g.action_phase();
            if top == id::BUSTLING_VILLAGE {
                let n = g.count(Loc::Supply, id::SETTLERS);
                g.drain(id::SETTLERS, n);
            } else {
                g.s.zones.bring_up(g.slot(id::SETTLERS));
            }
            g.play(id::SPECIALIST);
            g.step(card(id::BUSTLING_VILLAGE));
            while g.legal().contains(&Choice::Stop) {
                g.step(Choice::Stop);
            }
            let not = choice(&g, |h| h.played(id::BUSTLING_VILLAGE) == 1);
            g.step(not);
            let n = g.count(Loc::Discard(P0), id::BUSTLING_VILLAGE);
            assert_eq!(n, u8::from(top == id::BUSTLING_VILLAGE), "{}", top.name());
        }
    }
}
