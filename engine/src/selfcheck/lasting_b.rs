//! Scenes of the cards whose effect outlives the turn: Hireling, Samurai, Abundance, Secluded
//! Shrine, Monkey, Guardian, Haunted Woods, Corsair, Frigate and Road Network.

use super::kit::*;
use super::tests::{held, scene, scene_until};
use super::{run, Agent, Config, Phase, LASTING_B_POOL};
use crate::setup::Kingdom;

const COPPERS: [CardId; 10] = [id::COPPER; 10];
/// Enough for the eleven cards a doubled Haunted Woods leaves its owner with.
const DEEP: [CardId; 14] = [id::COPPER; 14];

/// P0 holds `hand` with an Action for each card of it, P1 holds `theirs`; both decks are Coppers.
fn start(piles: &[&str], hand: &[CardId], theirs: &[CardId]) -> Game {
    let mut g = Game::new(piles);
    g.arrange(P0, hand, &COPPERS, &[], &[]);
    g.arrange(P1, theirs, &COPPERS, &[], &[]);
    g.action_phase();
    g.set_actions(hand.len().max(1) as u8);
    g
}

/// P1 is at their Buy decision with `treasures` played and two Buys.
fn shop(g: &mut Game, treasures: &[CardId]) {
    g.buy_phase(P1, treasures);
    g.set_buys(2);
}

fn hand(g: &Game, p: Player) -> u16 {
    g.size(Loc::Hand(p))
}

/// A card at the start of each later turn, two for a Throne Room, which stays with it for good.
#[test]
fn hireling_draws_at_every_later_start_and_stays() {
    for (played, extra) in [(&[id::HIRELING][..], 1), (&[id::THRONE_ROOM, id::HIRELING], 2)] {
        let mut g = start(&["Hireling", "Throne Room"], played, &[]);
        g.play(played[0]);
        if played.len() > 1 {
            g.step(card(id::HIRELING));
        }
        for _ in 0..3 {
            g.next_turn();
            assert_eq!(g.turn().0, P1);
            g.next_turn();
            assert_eq!((g.turn().0, hand(&g, P0)), (P0, 5 + extra), "{played:?}");
            assert_eq!(g.size(Loc::InPlay(P0)), played.len() as u16);
        }
    }
}

/// The discard once, the coin at each later start, two coins for a Throne Room; a Moat keeps off the
/// discard and not the coins.
#[test]
fn samurai_cuts_the_hand_once_and_pays_each_turn() {
    for moat in [false, true] {
        let theirs = [id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::ESTATE];
        let mut g = start(&["Samurai", "Throne Room", "Moat"], &[id::THRONE_ROOM, id::SAMURAI], &theirs);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SAMURAI));
        while g.actor() == Some(P1) {
            let legal = g.legal();
            let wanted = [moat.then_some(card(id::MOAT)), Some(card(id::COPPER))];
            let answer = wanted.into_iter().flatten().find(|c| legal.contains(c));
            g.step(answer.unwrap_or(Choice::Stop));
        }
        assert_eq!(hand(&g, P1), if moat { 5 } else { 3 }, "moat {moat}");
        for _ in 0..2 {
            g.next_turn();
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P0, 2));
        }
        assert_eq!(g.size(Loc::InPlay(P0)), 2);
    }
}

/// Nothing as it is played; the next Action its player gains, in a later turn, brings a Buy and
/// three coins, once, and the card goes at that turn's Clean-up.
#[test]
fn abundance_waits_for_the_next_action_gained() {
    let mut g = start(&["Abundance", "Village"], &[id::ABUNDANCE], &[]);
    g.until(P0, Phase::Treasure);
    g.step(card(id::ABUNDANCE));
    g.next_turn();
    g.next_turn();
    assert_eq!((g.turn().0, g.count(Loc::InPlay(P0), id::ABUNDANCE)), (P0, 1));
    g.buy_phase(P0, &[id::GOLD]);
    g.set_buys(1);
    g.step(card(id::VILLAGE));
    assert_eq!((g.turn().0, g.coins(), g.pending()), (P0, 3, 0));
    g.step(card(id::SILVER));
    g.next_turn();
    g.next_turn();
    assert_eq!(g.count(Loc::InPlay(P0), id::ABUNDANCE), 0);
}

/// The next Treasure gained asks for up to two cards of the hand, once, whatever is chosen.
#[test]
fn secluded_shrine_trashes_at_the_next_treasure_gained() {
    for trashed in [0u8, 2] {
        let mut g = start(&["Secluded Shrine"], &[id::SECLUDED_SHRINE], &[]);
        g.play(id::SECLUDED_SHRINE);
        assert_eq!(g.coins(), 1);
        g.buy_phase(P0, &[id::GOLD]);
        g.set_buys(2);
        g.arrange(P0, &[id::ESTATE, id::ESTATE, id::COPPER], &COPPERS, &[], &[id::GOLD]);
        let before = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::SILVER));
        for _ in 0..trashed {
            g.step(card(id::ESTATE));
        }
        if trashed < 2 {
            g.step(Choice::Stop);
        }
        assert_eq!((g.count(Loc::Trash, id::ESTATE) - before, g.pending()), (trashed, 0));
    }
}

/// A card for each gain of the other player, two for two plays, and none for its owner's own; one at
/// the next start, then over.
#[test]
fn monkey_draws_at_the_other_player_s_gains_alone() {
    let mut g = start(&["Monkey", "Throne Room"], &[id::THRONE_ROOM, id::MONKEY], &[]);
    g.play(id::THRONE_ROOM);
    g.step(card(id::MONKEY));
    g.buy_phase(P0, &[id::GOLD]);
    g.set_buys(2);
    let before = hand(&g, P0);
    g.step(card(id::SILVER));
    assert_eq!(hand(&g, P0), before, "its owner's own gain");
    shop(&mut g, &[id::GOLD]);
    g.arrange(P0, &[], &COPPERS, &[], &[]);
    let before = hand(&g, P0);
    g.step(card(id::SILVER));
    assert_eq!(hand(&g, P0), before + 2);
    g.next_turn();
    assert_eq!((g.turn().0, hand(&g, P0), g.pending()), (P0, before + 4, 0));
}

/// In its owner's own turn too: the Curse their Witch hands out.
#[test]
fn monkey_draws_at_a_gain_in_its_owner_s_turn() {
    let mut g = start(&["Monkey", "Witch"], &[id::MONKEY, id::WITCH], &[]);
    g.play(id::MONKEY);
    g.play(id::WITCH);
    assert_eq!(hand(&g, P0), 3);
}

/// An Attack played after it does not reach its owner; a coin at the next start.
#[test]
fn guardian_keeps_an_attack_off_and_pays() {
    let mut g = Game::new(&["Guardian", "Witch"]);
    g.arrange(P0, &[id::GUARDIAN], &COPPERS, &[], &[]);
    g.arrange(P1, &[id::WITCH], &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Night);
    g.step(card(id::GUARDIAN));
    assert_eq!(g.turn().0, P1);
    g.arrange(P1, &[id::WITCH], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::WITCH);
    assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 0);
    g.next_turn();
    assert_eq!((g.turn().0, g.coins()), (P0, 1));
}

/// The whole hand onto the deck at a card bought, the last one put on top; three cards at the next
/// start. An Event brings nothing and a second Haunted Woods finds the hand empty.
#[test]
fn haunted_woods_puts_the_buyer_s_hand_on_the_deck() {
    let mut g = start(&["Haunted Woods"], &[id::HAUNTED_WOODS], &[]);
    g.play(id::HAUNTED_WOODS);
    shop(&mut g, &[id::GOLD]);
    g.arrange(P1, &[id::ESTATE, id::COPPER], &COPPERS, &[], &[id::GOLD]);
    g.step(card(id::SILVER));
    g.step(card(id::COPPER));
    assert_eq!((hand(&g, P1), g.size(Loc::Deck(P1))), (0, 12));
    assert_eq!(g.seen(P1, Loc::Deck(P1), id::ESTATE), 1);
    assert_eq!(g.seen(P0, Loc::Deck(P1), id::ESTATE), 0);
    g.next_turn();
    assert_eq!((g.turn().0, hand(&g, P0), g.pending()), (P0, 8, 0));
}

/// The first Silver or Gold of the other player's turn is trashed with its coins had, one for two
/// Corsairs; the second stays. A card at the next start.
#[test]
fn corsair_trashes_the_first_silver_or_gold_alone() {
    let mut g = start(&["Corsair"], &[id::CORSAIR, id::CORSAIR], &[]);
    g.play(id::CORSAIR);
    g.play(id::CORSAIR);
    g.next_turn();
    g.arrange(P1, &[id::SILVER, id::SILVER, id::GOLD], &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P1, Phase::Treasure);
    for c in [id::SILVER, id::SILVER, id::GOLD] {
        g.step(card(c));
    }
    assert_eq!(g.coins(), 7);
    assert_eq!((g.count(Loc::Trash, id::SILVER), g.count(Loc::Trash, id::GOLD)), (1, 0));
    g.next_turn();
    assert_eq!((g.turn().0, hand(&g, P0)), (P0, 7));
}

/// After each Action of the other player, a replay too, the hand is cut to four; two Frigates cut no
/// lower.
#[test]
fn frigate_cuts_the_hand_after_each_action() {
    let mut g = start(&["Frigate", "Village"], &[id::FRIGATE, id::FRIGATE], &[]);
    g.play(id::FRIGATE);
    g.play(id::FRIGATE);
    assert_eq!(g.coins(), 6);
    g.next_turn();
    g.arrange(P1, &[id::VILLAGE, id::VILLAGE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::VILLAGE);
    assert_eq!(hand(&g, P1), 6);
    g.step(card(id::COPPER));
    assert_eq!(hand(&g, P1), 4);
    g.next_turn();
    assert_eq!((g.turn().0, g.pending()), (P0, 0));
}

/// Five cards are one too many.
#[test]
fn frigate_leaves_four_cards_of_five() {
    let mut g = start(&["Frigate", "Festival"], &[id::FRIGATE], &[]);
    g.play(id::FRIGATE);
    g.next_turn();
    g.arrange(P1, &[&[id::FESTIVAL][..], &[id::COPPER; 5]].concat(), &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::FESTIVAL);
    assert_eq!(hand(&g, P1), 4);
}

/// A replay by a Royal Carriage is a play as any other: the cards it draws are cut again.
#[test]
fn frigate_cuts_the_hand_after_a_replay_by_royal_carriage() {
    let mut g = start(&["Frigate", "Smithy", "Royal Carriage"], &[id::FRIGATE], &[]);
    g.play(id::FRIGATE);
    g.next_turn();
    let hand_of = [id::SMITHY, id::COPPER, id::COPPER, id::COPPER];
    g.arrange(P1, &hand_of, &COPPERS, &[], &[]);
    g.to_mat(P1, id::ROYAL_CARRIAGE);
    g.ask_everything();
    g.action_phase();
    g.play(id::SMITHY);
    let cut = |g: &mut Game| {
        g.step(card(id::FRIGATE));
        assert_eq!(hand(g, P1), if g.count(Loc::Tavern(P1), id::ROYAL_CARRIAGE) > 0 { 6 } else { 7 });
        while hand(g, P1) > 4 {
            g.step(card(id::COPPER));
        }
    };
    cut(&mut g);
    g.call_carriage();
    cut(&mut g);
    assert_eq!(hand(&g, P1), 4);
}

/// A card for each Victory card the other player gains, for good; none for its owner's.
#[test]
fn road_network_draws_at_the_other_player_s_victory_cards() {
    let kingdom = Kingdom::from_names(&["Village"], &["Road Network"]).expect("a kingdom");
    let mut g = Game::of(kingdom, Rules::default(), 5);
    g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
    g.set_buys(2);
    g.step(card(id::ROAD_NETWORK));
    let before = hand(&g, P0);
    g.step(card(id::ESTATE));
    assert_eq!(g.turn().0, P1);
    assert_eq!(hand(&g, P0), 5, "{before}");
    for _ in 0..2 {
        shop(&mut g, &[id::GOLD, id::GOLD]);
        let before = hand(&g, P0);
        g.step(card(id::ESTATE));
        assert_eq!(hand(&g, P0), before + 1);
        g.step(card(id::SILVER));
        assert_eq!(hand(&g, P0), before + 1, "a Silver is no Victory card");
        g.next_turn();
        g.next_turn();
    }
}

/// The Actions of these cards, with what one play gives: coins at once, and coins and cards more
/// than five at the start of the next turn.
const ACTIONS: [(CardId, u16, u16, u16); 7] = [
    (id::HIRELING, 0, 0, 1),
    (id::SAMURAI, 0, 1, 0),
    (id::SECLUDED_SHRINE, 1, 0, 0),
    (id::MONKEY, 0, 0, 1),
    (id::HAUNTED_WOODS, 0, 0, 3),
    (id::CORSAIR, 2, 0, 1),
    (id::FRIGATE, 3, 0, 0),
];

const PILES: [&str; 9] = [
    "Hireling",
    "Samurai",
    "Secluded Shrine",
    "Monkey",
    "Haunted Woods",
    "Corsair",
    "Frigate",
    "Throne Room",
    "Royal Carriage",
];

/// P0's next turn: its coins and the size of its hand.
fn next_start(g: &mut Game) -> (u16, u16) {
    g.next_turn();
    while g.turn().0 != P0 {
        g.next_turn();
    }
    (g.coins(), hand(g, P0))
}

/// Twice by Throne Room and by a Royal Carriage call: each later half comes twice, and the card
/// that repeated it stays with it until then.
#[test]
fn a_replayed_card_gives_its_later_half_twice() {
    for (c, now, coins, cards) in ACTIONS {
        for carriage in [false, true] {
            let held = if carriage { vec![c] } else { vec![id::THRONE_ROOM, c] };
            let mut g = start(&PILES, &held, &[]);
            g.arrange(P0, &held, &DEEP, &[], &[]);
            if carriage {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
                g.play(c);
                g.call_carriage();
            } else {
                g.play(id::THRONE_ROOM);
                g.step(card(c));
            }
            assert_eq!(g.coins(), 2 * now, "{c:?} {carriage}");
            assert_eq!(next_start(&mut g), (2 * coins, 5 + 2 * cards), "{c:?} {carriage}");
            let other = if carriage { id::ROYAL_CARRIAGE } else { id::THRONE_ROOM };
            assert_eq!(g.count(Loc::InPlay(P0), other), 1, "{c:?} {carriage}");
        }
    }
}

/// Played as a Way the card sets nothing up and attacks nobody.
#[test]
fn a_way_in_its_place_leaves_nothing_behind() {
    for (c, ..) in ACTIONS {
        let mut g = Game::traits(&[c.name()], &["Way of the Sheep"], &[]);
        let theirs = [id::COPPER; 5];
        g.arrange(P0, &[c], &COPPERS, &[], &[]);
        g.arrange(P1, &theirs, &COPPERS, &[], &[]);
        g.action_phase();
        g.play(c);
        g.step(Choice::Card(id::WAY_OF_THE_SHEEP));
        assert_eq!((g.coins(), hand(&g, P1), g.pending()), (2, 5, 0), "{c:?}");
        assert_eq!(next_start(&mut g), (0, 5), "{c:?}");
        assert_eq!(g.count(Loc::InPlay(P0), c), 0, "{c:?}");
    }
}

/// An extra turn of the owner is a turn: the later half comes there, and what lasts until it ends.
#[test]
fn an_extra_turn_takes_the_later_half() {
    for (c, _, coins, cards) in ACTIONS {
        let mut g = start(&["Outpost", c.name()], &[c, id::OUTPOST], &[]);
        g.play(c);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P0, TurnKind::Outpost), "{c:?}");
        assert_eq!((g.coins(), hand(&g, P0)), (coins, 3 + cards), "{c:?}");
    }
}

/// Played in a possessed turn it is the possessed player's: their own turn follows at once and
/// takes the later half.
#[test]
fn played_in_a_possessed_turn_it_is_the_possessed_player_s() {
    for (c, now, coins, cards) in ACTIONS {
        let mut g = possessed(&[c.name()], &[c], &COPPERS);
        g.play(c);
        assert_eq!(g.coins(), now, "{c:?}");
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal), "{c:?}");
        assert_eq!((g.coins(), hand(&g, P1)), (coins, 5 + cards), "{c:?}");
    }
}

/// Two copies are two effects.
#[test]
fn two_copies_give_two_later_halves() {
    for (c, now, coins, cards) in ACTIONS {
        let mut g = start(&[c.name()], &[c, c], &[]);
        g.arrange(P0, &[c, c], &DEEP, &[], &[]);
        g.play(c);
        g.play(c);
        assert_eq!(g.coins(), 2 * now, "{c:?}");
        assert_eq!(next_start(&mut g), (2 * coins, 5 + 2 * cards), "{c:?}");
    }
    let mut g = Game::new(&["Guardian"]);
    g.arrange(P0, &[id::GUARDIAN, id::GUARDIAN], &COPPERS, &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Night);
    g.step(card(id::GUARDIAN));
    g.step(card(id::GUARDIAN));
    assert_eq!(next_start(&mut g), (2, 5));
}

/// Both Abundances answer the one Action gained, and each of two Shrines asks for its own two
/// cards at the one Treasure.
#[test]
fn two_copies_both_answer_the_next_gain() {
    let mut g = start(&["Abundance", "Village"], &[id::ABUNDANCE, id::ABUNDANCE], &[]);
    g.until(P0, Phase::Treasure);
    g.step(card(id::ABUNDANCE));
    g.step(card(id::ABUNDANCE));
    g.next_turn();
    g.next_turn();
    g.buy_phase(P0, &[id::GOLD]);
    g.set_buys(1);
    g.step(card(id::VILLAGE));
    while g.asks().is_some_and(|a| a.2 == 1) {
        g.step(card(id::ABUNDANCE));
    }
    assert_eq!((g.coins(), g.buys(), g.pending()), (6, 2, 0));

    let mut g = start(&["Secluded Shrine"], &[id::SECLUDED_SHRINE, id::SECLUDED_SHRINE], &[]);
    g.play(id::SECLUDED_SHRINE);
    g.play(id::SECLUDED_SHRINE);
    g.buy_phase(P0, &[id::GOLD]);
    g.set_buys(2);
    g.arrange(P0, &[id::ESTATE; 5], &COPPERS, &[], &[id::GOLD]);
    g.step(card(id::SILVER));
    for _ in 0..16 {
        match g.asks() {
            Some((_, Asker::Card(id::SECLUDED_SHRINE), _)) => g.step(card(id::ESTATE)),
            Some((_, _, 1)) => g.step(card(id::SECLUDED_SHRINE)),
            _ => break,
        }
    }
    assert_eq!((hand(&g, P0), g.pending()), (1, 0));
}

/// What the possessed player buys goes to the possessor: their own gain, at which their Monkey
/// draws nothing.
#[test]
fn a_possessed_purchase_is_the_possessor_s_gain() {
    let mut g = Game::new(&["Monkey", "Possession"]);
    g.arrange(P0, &[id::MONKEY, id::POSSESSION], &COPPERS, &[], &[]);
    g.arrange(P1, &[], &COPPERS, &[], &[]);
    g.action_phase();
    g.set_actions(2);
    g.play(id::MONKEY);
    g.play(id::POSSESSION);
    g.next_turn();
    assert_eq!((g.turn().1, hand(&g, P0)), (TurnKind::Possessed, 5));
    shop(&mut g, &[id::GOLD]);
    let before = hand(&g, P0);
    g.step(card(id::SILVER));
    assert_eq!(hand(&g, P0), before, "the possessor's own gain");
}

/// With nothing to draw the listeners stay, and draw at a later gain.
#[test]
fn a_monkey_with_nothing_to_draw_goes_on_listening() {
    let mut g = start(&["Monkey"], &[id::MONKEY], &[]);
    g.play(id::MONKEY);
    g.next_turn();
    g.arrange(P0, &[], &[], &[], &[]);
    shop(&mut g, &[id::GOLD, id::GOLD]);
    g.set_buys(3);
    g.step(card(id::SILVER));
    assert_eq!(hand(&g, P0), 0);
    g.arrange(P0, &[], &COPPERS, &[], &[]);
    g.step(card(id::SILVER));
    assert_eq!(hand(&g, P0), 1);
}

/// What Monkey and Road Network draw, only their owner knows.
#[test]
fn the_other_player_does_not_see_a_card_drawn_at_their_gain() {
    for monkey in [true, false] {
        let kingdom = Kingdom::from_names(&["Monkey"], &["Road Network"]).expect("a kingdom");
        let worlds = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = Game::of(kingdom, Rules::default(), 5);
            g.arrange(P0, &[id::MONKEY], &[], &[], &[]);
            g.action_phase();
            if monkey {
                g.play(id::MONKEY);
            } else {
                g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
                g.step(card(id::ROAD_NETWORK));
            }
            if g.turn().0 == P0 {
                g.next_turn();
            }
            shop(&mut g, &[id::GOLD, id::GOLD, id::GOLD]);
            let mut top = vec![x];
            top.extend([id::COPPER; 8]);
            top.push(y);
            g.arrange(P0, &[], &top, &[], &[]);
            g
        });
        let gained = if monkey { id::SILVER } else { id::ESTATE };
        unseen(P1, worlds, &[card(gained)]);
    }
}

/// The order in which the buyer put their hand on the deck is theirs alone.
#[test]
fn the_order_under_haunted_woods_is_the_buyer_s_secret() {
    // A Guardian comes to the hand, and the window of its gain waits below the question for the second
    // effect.
    for (bought, held) in [(id::SILVER, id::DUCHY), (id::GUARDIAN, id::GUARDIAN)] {
        let mut worlds = [0, 1].map(|_| {
            let mut g =
                start(&["Haunted Woods", "Guardian", "Throne Room"], &[id::THRONE_ROOM, id::HAUNTED_WOODS], &[]);
            g.play(id::THRONE_ROOM);
            g.step(card(id::HAUNTED_WOODS));
            shop(&mut g, &[id::GOLD]);
            let more = if bought == held { &[id::ESTATE][..] } else { &[id::ESTATE, held] };
            g.arrange(P1, more, &COPPERS, &[], &[]);
            // Else the run loop puts the last card, and the window is gone with it.
            g.ask_everything();
            g.step(card(bought));
            g.step(card(id::HAUNTED_WOODS));
            g
        });
        assert_eq!(hand(&worlds[0], P1), 2);
        for (i, picks) in [[id::ESTATE, held], [held, id::ESTATE]].into_iter().enumerate() {
            for (g, c) in worlds.iter_mut().zip(picks) {
                if hand(g, P1) > 0 {
                    g.step(card(c));
                }
            }
            assert!(worlds[0].s.observe(P0) == worlds[1].s.observe(P0), "{bought:?}, card {i}");
        }
        assert!(worlds[0].s.observe(P1) != worlds[1].s.observe(P1));
    }
}

/// Its coin comes at the start of an extra turn too.
#[test]
fn guardian_pays_in_an_extra_turn() {
    let mut g = start(&["Guardian", "Outpost"], &[id::OUTPOST, id::GUARDIAN], &[]);
    g.play(id::OUTPOST);
    g.until(P0, Phase::Night);
    g.step(card(id::GUARDIAN));
    assert_eq!((g.turn().1, g.coins()), (TurnKind::Outpost, 1));
}

/// A Ruins is an Action card: the one a Cultist hands out in the other player's turn uses the wait
/// up, to no use.
#[test]
fn a_ruins_gained_in_the_other_turn_uses_abundance_up() {
    let mut g = start(&["Abundance", "Cultist"], &[id::ABUNDANCE], &[id::CULTIST]);
    g.until(P0, Phase::Treasure);
    g.step(card(id::ABUNDANCE));
    g.next_turn();
    g.arrange(P1, &[id::CULTIST], &COPPERS, &[], &[]);
    g.action_phase();
    g.play(id::CULTIST);
    assert_eq!((g.turn().0, g.coins(), g.buys(), g.pending()), (P1, 0, 1, 0));
    g.next_turn();
    assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, 0, 1));
}

/// Q-0020 and the errata of February 2025: what a Throne Room in the Supply made the second play set up
/// is lost as the turn ends, and works until then. Two Shrines hear a Treasure gained in the turn of the
/// play, one a later one.
#[test]
fn a_lost_play_of_a_shrine_works_until_the_turn_ends() {
    for now in [true, false] {
        let piles = ["Secluded Shrine", "Band of Misfits", "Throne Room", "Village"];
        let mut g = start(&piles, &[id::BAND_OF_MISFITS, id::SECLUDED_SHRINE], &[]);
        for c in [id::BAND_OF_MISFITS, id::THRONE_ROOM, id::SECLUDED_SHRINE] {
            g.step(card(c));
        }
        assert_eq!(g.pending(), 1, "the lost play waits in the entry of the other");
        if !now {
            g.next_turn();
            g.next_turn();
        }
        g.buy_phase(P0, &[id::GOLD]);
        g.set_buys(1);
        g.arrange(P0, &[id::ESTATE; 5], &COPPERS, &[], &[]);
        g.step(card(id::SILVER));
        let mut trashed = 0;
        while g.turn().0 == P0 {
            match g.asks() {
                Some((_, Asker::Card(id::SECLUDED_SHRINE), _)) => {
                    g.step(card(id::ESTATE));
                    trashed += 1;
                }
                Some((_, _, 1)) => g.step(card(id::SECLUDED_SHRINE)),
                _ => g.step(Choice::Stop),
            }
        }
        assert_eq!(trashed, if now { 4 } else { 2 }, "in the turn of the play: {now}");
    }
}

/// What the other player may not tell: the hand a Shrine trashes from, and the cards discarded to a
/// Samurai or a Frigate under the last one.
#[test]
fn a_hand_that_a_shrine_or_an_attack_asks_about_stays_hidden() {
    // The two cards change places between the hand and the middle of the deck.
    // Both come before the Estate in the order a set is picked in.
    let pairs = [(id::SILVER, id::GOLD), (id::GOLD, id::SILVER)];
    let deck = |other| [&COPPERS[..5], &[other], &COPPERS[..5]].concat();
    let worlds = pairs.map(|(hidden, other)| {
        let mut g = start(&["Secluded Shrine"], &[id::SECLUDED_SHRINE], &[]);
        g.play(id::SECLUDED_SHRINE);
        g.buy_phase(P0, &[id::GOLD]);
        g.set_buys(2);
        g.arrange(P0, &[hidden, id::ESTATE, id::COPPER], &deck(other), &[], &[]);
        g.ask_everything();
        g
    });
    // The Copper comes first in the order a set is picked in: in both worlds there is more to pick.
    unseen(P1, worlds, &[card(id::SILVER), card(id::SECLUDED_SHRINE), card(id::COPPER), Choice::Stop]);

    for by in [id::SAMURAI, id::FRIGATE] {
        let mut worlds = pairs.map(|(hidden, other)| {
            let theirs = [id::VILLAGE, hidden, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
            let mut g = start(&["Samurai", "Frigate", "Village"], &[by], &[]);
            if by == id::FRIGATE {
                g.play(by);
                g.next_turn();
                g.arrange(P1, &theirs, &deck(other), &[], &[]);
                g.action_phase();
                g.play(id::VILLAGE);
            } else {
                g.arrange(P1, &theirs[1..], &deck(other), &[], &[]);
                g.play(by);
            }
            g.ask_everything();
            (g, hidden)
        });
        for (g, hidden) in &mut worlds {
            for c in [*hidden, id::ESTATE] {
                assert_eq!(g.actor(), Some(P1), "{by:?}");
                g.step(card(c));
            }
        }
        let [(a, _), (b, _)] = &worlds;
        assert!(a.s.observe(P0) == b.s.observe(P0), "{by:?}");
        assert!(a.s.observe(P1) != b.s.observe(P1), "{by:?}");
    }
}

/// A Duration that is not in play as the turn ends leaves nothing for later
/// (`docs/rules/cards/seaside.md`).
#[test]
fn a_card_out_of_play_loses_its_later_half() {
    for (c, ..) in ACTIONS {
        let mut g = start(&[c.name()], &[c], &[]);
        g.play(c);
        let slot = g.s.slot_of(c).expect("a pile");
        g.run_steps(&[crate::turn::Step::Trash { player: P0, card: slot, from: Loc::InPlay(P0), unheard: None }]);
        assert_eq!(next_start(&mut g), (0, 5), "{c:?}");
        assert_eq!(g.pending(), 0, "{c:?}");
    }
}

/// The card that repeated one of these leaves play, in its own turn or in the other player's: what the
/// repeats left for later goes with it, and the first play's stays (`docs/rules/cards/seaside.md`).
#[test]
fn a_repeater_out_of_play_leaves_the_later_half_of_the_first_play() {
    let trash = |g: &mut Game, c: CardId| {
        let card = g.slot(c);
        g.run_steps(&[crate::turn::Step::Trash { player: P0, card, from: Loc::InPlay(P0), unheard: None }]);
        assert_eq!(g.count(Loc::InPlay(P0), c), 0);
    };
    for (c, _, coins, cards) in ACTIONS {
        for by in [id::THRONE_ROOM, id::CROWN, id::KINGS_COURT] {
            for theirs in [false, true] {
                let mut g = start(&[c.name(), by.name()], &[by, c], &[]);
                g.play(by);
                g.step(card(c));
                while g.asks().is_some_and(|a| a.2 != 0) {
                    g.step(Choice::Stop);
                }
                if theirs {
                    g.next_turn();
                }
                trash(&mut g, by);
                assert_eq!(next_start(&mut g), (coins, 5 + cards), "{c:?} {by:?} {theirs}");
                assert_eq!(g.count(Loc::InPlay(P0), c), 1, "{c:?} {by:?} {theirs}");
            }
        }
    }
    // The next gain is heard once; in this turn as often as the card was played.
    for (c, gained, by, times) in [
        (id::ABUNDANCE, id::VILLAGE, id::CROWN, 2),
        (id::ABUNDANCE, id::VILLAGE, id::KINGS_CACHE, 3),
        (id::SECLUDED_SHRINE, id::SILVER, id::CROWN, 2),
        (id::SECLUDED_SHRINE, id::SILVER, id::KINGS_COURT, 3),
    ] {
        for now in [true, false] {
            let mut g = start(&[c.name(), by.name(), "Village"], &[by, c], &[]);
            if c == id::ABUNDANCE {
                g.until(P0, Phase::Treasure);
            }
            g.play(by);
            g.step(card(c));
            trash(&mut g, by);
            if !now {
                g.next_turn();
                g.next_turn();
            }
            g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            g.set_buys(3);
            g.ask_everything();
            g.step(card(gained));
            let mut heard = 0;
            while g.asks().is_some_and(|a| a.2 != 0) {
                let due = g.legal().contains(&card(c));
                heard += u8::from(due);
                g.step(if due { card(c) } else { Choice::Stop });
            }
            assert_eq!(heard, if now { times } else { 1 }, "{c:?} {by:?} {now}");
        }
    }
}

/// The records of the self-check on games made by hand. A gain's window can open while a turn starts,
/// and the step that answers it can end that turn: what acts there is no effect the start owed.
mod records {
    use super::*;

    fn of(piles: &[&str], mine: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, mine, &DEEP, &[], &[]);
        g.arrange(P1, theirs, &DEEP, &[], &[]);
        g
    }

    /// The Silver of an Amulet as the turn starts: the Shrine trashes of the hand the turn opens with.
    #[test]
    fn a_shrine_that_hears_a_gain_as_the_turn_starts() {
        let hand = [id::VILLAGE, id::SECLUDED_SHRINE, id::AMULET];
        let g = of(&["Secluded Shrine", "Amulet", "Village"], &hand, &[]);
        let [village, shrine, amulet, copper] = [id::VILLAGE, id::SECLUDED_SHRINE, id::AMULET, id::COPPER].map(card);
        let script = [village, shrine, amulet, Choice::Mode(0), Choice::Mode(2), copper, copper];
        scene_until(g, &script, 4);
    }

    /// An Action gained as the turn starts pays the Abundance that waits: the turn opens with a Buy and
    /// three coins more.
    #[test]
    fn an_abundance_paid_as_the_turn_starts() {
        let g = of(&["Abundance", "Cobbler", "Village"], &[id::ABUNDANCE, id::COBBLER], &[]);
        scene_until(g, &[id::ABUNDANCE, id::COBBLER, id::VILLAGE].map(card), 4);
    }

    /// The other player's Monkey hears that gain, and both players' draws of the turn are their own.
    #[test]
    fn a_monkey_that_hears_a_gain_as_the_other_turn_starts() {
        let g = of(&["Monkey", "Cobbler", "Village"], &[id::COBBLER], &[id::MONKEY]);
        scene_until(g, &[id::COBBLER, id::MONKEY, id::VILLAGE].map(card), 5);
    }

    /// The Monkey's owner has a Debt and nothing to pay it: the purchase that ends the other player's turn
    /// runs through the whole of theirs, whose start owes the Monkey's card.
    #[test]
    fn a_monkey_whose_owner_s_turn_passes_in_one_step() {
        for bought in [id::COPPER, id::ESTATE] {
            let mut g = Game::new(&["Monkey", "City Quarter"]);
            g.arrange(P0, &[id::MONKEY], &[id::CURSE; 10], &[], &[]);
            g.arrange(P1, &[id::SILVER], &DEEP, &[], &[]);
            g.set_debt(P0, 3);
            scene_until(g, &[id::MONKEY, id::SILVER, bought].map(card), 4);
        }
    }

    /// A Cobbler's owner gains an Estate to the hand as their turn starts, with a Debt and nothing to play:
    /// the step ends the turn, and the draw of the other player's Monkey is none of that turn's.
    #[test]
    fn a_monkey_that_hears_the_gain_of_a_turn_that_passes_in_one_step() {
        let mut g = Game::new(&["Monkey", "Cobbler", "City Quarter"]);
        g.arrange(P0, &[], &[id::MONKEY; 5], &[], &[]);
        g.arrange(P1, &[id::COBBLER], &[id::CURSE; 10], &[], &[]);
        g.set_debt(P1, 3);
        scene_until(g, &[id::COBBLER, id::MONKEY, id::ESTATE].map(card), 5);
    }

    /// A Beggar shown at an Enchantress gains the Silver a Shrine waits for, and then the Enchantress is
    /// played as a Way: what that takes back is its own.
    #[test]
    fn a_shrine_used_up_before_a_way_takes_the_attack_back() {
        let piles = ["Secluded Shrine", "Beggar", "Enchantress", "Village"];
        let mut g = Game::traits(&piles, &["Way of the Sheep"], &[]);
        g.arrange(P0, &[id::SECLUDED_SHRINE], &[id::BEGGAR; 5], &[], &[]);
        g.arrange(P1, &[id::ENCHANTRESS], &DEEP, &[], &[]);
        let script = [id::SECLUDED_SHRINE, id::ENCHANTRESS, id::BEGGAR, id::WAY_OF_THE_SHEEP].map(card);
        scene_until(g, &script, 4);
    }

    /// The other player's Monkey draws between the two Silvers of a Beggar shown at an Attack.
    #[test]
    fn a_monkey_that_draws_between_a_beggar_s_silvers() {
        for deck in [&DEEP[..], &[]] {
            let mut g = Game::new(&["Monkey", "Beggar", "Militia"]);
            g.arrange(P0, &[id::MONKEY, id::MILITIA], deck, &[], &[]);
            g.arrange(P1, &[id::BEGGAR], &DEEP, &[], &[]);
            g.set_actions(2);
            scene(g, &[id::MONKEY, id::MILITIA, id::BEGGAR].map(card));
        }
    }

    /// The Monkey's draw comes a step after the gain, once the gainer has answered a window of it: it is not
    /// the card a Soothsayer owes for a Curse.
    #[test]
    fn a_monkey_that_draws_a_step_after_the_gain() {
        let k = Kingdom::from_names(&["Monkey", "Soothsayer", "Underling"], &["Trappers' Lodge"]).expect("a kingdom");
        for lodge in [false, true] {
            let mut g = Game::of(k, Rules::default(), 5);
            g.arrange(P0, &[id::MONKEY], &DEEP, &[], &[]);
            g.arrange(P1, &[id::SOOTHSAYER], &DEEP, &[], &[]);
            let mut script = vec![card(id::MONKEY), card(id::SOOTHSAYER)];
            script.extend(lodge.then_some(card(id::TRAPPERS_LODGE)));
            scene_until(g, &script, 4);
        }
    }

    /// The Skulk a Way copies brings a Gold: a Shrine trashes of the hand the Way leaves.
    #[test]
    fn a_shrine_that_trashes_at_the_gain_of_a_way() {
        let mut g = Game::traits(&["Secluded Shrine", "Village", "Skulk"], &["Way of the Rat"], &[]);
        let hand = [id::VILLAGE, id::SECLUDED_SHRINE, id::SKULK, id::COPPER, id::ESTATE, id::ESTATE];
        g.arrange(P0, &hand, &DEEP, &[], &[]);
        let [village, shrine, skulk, rat, copper, estate] =
            [id::VILLAGE, id::SECLUDED_SHRINE, id::SKULK, id::WAY_OF_THE_RAT, id::COPPER, id::ESTATE].map(card);
        scene(g, &[village, Choice::Stop, shrine, Choice::Stop, skulk, rat, copper, estate, estate]);
    }

    /// The other player's last step makes the Abundance's owner gain an Action and ends the turn: nothing
    /// is paid, and the owner's turn starts with one Buy and no coins.
    #[test]
    fn an_abundance_used_up_as_the_other_turn_ends() {
        let mut g = Game::new(&["Abundance", "Cultist", "City Quarter"]);
        g.arrange(P0, &[id::ABUNDANCE], &DEEP, &[], &[]);
        g.arrange(P1, &[id::CULTIST], &[id::CURSE; 10], &[], &[]);
        g.set_debt(P1, 3);
        scene_until(g, &[id::ABUNDANCE, id::CULTIST].map(card), 4);
    }

    /// The owner of a Road Network has nothing to draw when it acts, and gains a Curse after it in the
    /// same step.
    #[test]
    fn a_road_network_that_draws_nothing_before_a_curse_comes() {
        let k = Kingdom::from_names(&["Replace", "Village"], &["Road Network"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 5);
        g.arrange(P0, &[], &[id::REPLACE; 5], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::GOLD], &[], &[], &[]);
        let replace = card(id::REPLACE);
        let script = [Choice::Mode(0), card(id::ROAD_NETWORK), replace, card(id::ESTATE)];
        scene_until(g, &script, 4);
    }

    /// The Victory card bought as the turn ends, with nothing left to draw, with the -1 Card token
    /// and with neither.
    #[test]
    fn a_road_network_that_hears_the_last_gain_of_a_turn() {
        for (deck, token) in [(&DEEP[..], false), (&DEEP, true), (&[], false)] {
            let k = Kingdom::from_names(&["Relic", "Village"], &["Road Network"]).expect("a kingdom");
            let mut g = Game::of(k, Rules::default(), 5);
            g.arrange(P0, &[id::GOLD, id::GOLD], deck, &[], &[]);
            g.arrange(P1, &[id::RELIC, id::GOLD], &DEEP, &[], &[]);
            let relic = token.then_some(card(id::RELIC));
            let mut script = vec![card(id::GOLD), card(id::GOLD), card(id::ROAD_NETWORK)];
            script.extend(relic);
            script.extend([id::GOLD, id::ESTATE].map(card));
            scene_until(g, &script, 4);
        }
    }

    /// The Silver of a Boon is a gain that a Monkey and a Shrine hear.
    #[test]
    fn a_monkey_and_a_shrine_that_hear_the_silver_of_a_boon() {
        let mut g = of(&["Monkey", "Bard", "Secluded Shrine", "Village"], &[id::MONKEY], &[]);
        let hand = [id::VILLAGE, id::SECLUDED_SHRINE, id::BARD, id::ESTATE];
        g.arrange(P1, &hand, &DEEP, &[], &[]);
        g.set_boons(&[id::THE_MOUNTAINS_GIFT], &[]);
        let script = [id::MONKEY, id::VILLAGE, id::SECLUDED_SHRINE, id::BARD, id::ESTATE].map(card);
        scene_until(g, &script, 4);
    }

    /// In its owner's turn a Road Network draws before the gainer is asked for the Watchtower they hold.
    #[test]
    fn a_road_network_that_draws_before_a_watchtower_is_asked() {
        let k = Kingdom::from_names(&["Swindler", "Watchtower"], &["Road Network"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 5);
        g.arrange(P0, &[id::GOLD, id::GOLD], &[id::SWINDLER; 5], &[], &[]);
        g.arrange(P1, &[], &[[id::WATCHTOWER; 5], [id::ESTATE; 5]].concat(), &[], &[]);
        // The Estate is all that costs as much.
        let script = [Choice::Mode(0), card(id::ROAD_NETWORK), card(id::SWINDLER)];
        let before = g.count(Loc::Supply, id::ESTATE);
        let s = scene_until(g, &script, 4);
        let swindled = s.count(Loc::Supply, s.slot_of(id::ESTATE).expect("a pile"));
        assert_eq!(swindled, before - 1, "the Estate came");
    }

    /// An Abundance pays in the purchase in which a Galleria counts the Buys.
    #[test]
    fn an_abundance_paid_beside_a_galleria() {
        let mut g = of(&["Galleria", "Abundance", "Village"], &[id::GALLERIA, id::ABUNDANCE, id::GOLD], &[]);
        g.set_buys(1);
        scene_until(g, &[id::GALLERIA, id::ABUNDANCE, id::GOLD, id::VILLAGE, id::VILLAGE].map(card), 3);
    }

    /// The cut comes once a Cursed Village has drawn to six, in the same step when the hand leaves no
    /// choice.
    #[test]
    fn a_frigate_that_cuts_what_a_cursed_village_drew() {
        for hand in [&[id::CURSED_VILLAGE][..], &[id::CURSED_VILLAGE, id::ESTATE]] {
            for ways in [&[][..], &["Way of the Sheep"]] {
                let mut g = Game::traits(&["Frigate", "Cursed Village"], ways, &[]);
                g.arrange(P0, &[id::FRIGATE], &DEEP, &[], &[]);
                g.arrange(P1, hand, &DEEP, &[], &[]);
                scene_until(g, &[id::FRIGATE, id::CURSED_VILLAGE].map(card), 4);
            }
        }
    }

    /// The same for the other Actions whose record counts the hand they leave, and for the card a play that
    /// an Enchantress replaced draws.
    #[test]
    fn a_frigate_that_cuts_the_hand_another_action_leaves() {
        let rich = [&[id::COPPER; 6][..], &[id::SILVER]].concat();
        for (by, script) in [
            (id::FIRST_MATE, vec![card(id::FIRST_MATE), Choice::Stop]),
            (id::INNKEEPER, vec![card(id::INNKEEPER), Choice::Mode(1), card(id::COPPER), card(id::COPPER)]),
            (id::INNKEEPER, vec![card(id::INNKEEPER), Choice::Mode(0)]),
            (id::MARQUIS, vec![card(id::MARQUIS)]),
            (id::MAROON, vec![card(id::MAROON), card(id::COPPER)]),
            (id::SWAMP_SHACKS, vec![card(id::SWAMP_SHACKS)]),
            (id::MONUMENT, vec![card(id::MONUMENT)]),
            (id::MAGNATE, vec![card(id::MAGNATE)]),
        ] {
            for held in [&[id::COPPER; 6][..], &rich] {
                let mut g = Game::new(&["Frigate", by.name()]);
                g.arrange(P0, &[id::FRIGATE], &DEEP, &[], &[]);
                g.arrange(P1, &[&[by], held].concat(), &COPPERS, &[], &[]);
                scene_until(g, &[&[card(id::FRIGATE)], &script[..]].concat(), 4);
            }
        }
        let mut g = Game::new(&["Frigate", "Enchantress", "Throne Room", "Village"]);
        g.arrange(P0, &[id::ENCHANTRESS, id::VILLAGE, id::FRIGATE], &DEEP, &[], &[]);
        g.arrange(P1, &[&[id::VILLAGE][..], &[id::COPPER; 6]].concat(), &COPPERS, &[], &[]);
        scene_until(g, &[id::VILLAGE, id::FRIGATE, id::ENCHANTRESS, id::VILLAGE].map(card), 4);
    }

    /// The Shrine that hears a Treasure Map's first Gold trashes between the Golds: over two steps, as its
    /// player picks one card and then no more.
    #[test]
    fn a_shrine_that_trashes_between_the_golds_of_two_maps() {
        for picks in [&[][..], &[id::ESTATE], &[id::ESTATE, id::COPPER]] {
            let mut g = Game::traits(&["Secluded Shrine", "Treasure Map", "Village"], &["Tomb"], &[]);
            let hand = [id::VILLAGE, id::SECLUDED_SHRINE, id::TREASURE_MAP, id::TREASURE_MAP, id::ESTATE, id::COPPER];
            g.arrange(P0, &hand, &[id::GOLD; 10], &[], &[]);
            g.ask_everything();
            let script = [&[id::VILLAGE, id::SECLUDED_SHRINE, id::TREASURE_MAP], picks].concat();
            let script: Vec<Choice> = script.into_iter().map(card).collect();
            let trashed = held(&g.s, Loc::Trash, id::ESTATE);
            let end = scene_until(g, &script, 5);
            assert_eq!(held(&end, Loc::Trash, id::ESTATE) - trashed, u8::from(!picks.is_empty()));
        }
    }

    /// In its owner's turn a Monkey hears the other player's gain before that player is asked about a
    /// Watchtower.
    #[test]
    fn a_watchtower_asked_about_after_a_monkey() {
        for monkeys in [1, 2] {
            let mut g = Game::traits(&["Monkey", "Watchtower", "Village", "Throne Room"], &["Bargain"], &[]);
            let by = if monkeys == 2 { id::THRONE_ROOM } else { id::VILLAGE };
            g.arrange(P0, &[by, id::MONKEY, id::GOLD, id::GOLD], &DEEP, &[], &[]);
            g.arrange(P1, &[id::WATCHTOWER, id::ESTATE], &DEEP, &[], &[]);
            g.ask_everything();
            let mut script = [by, id::MONKEY].map(card).to_vec();
            script.extend([Choice::Mode(0), card(id::BARGAIN), card(id::VILLAGE)]);
            script.extend(vec![card(id::MONKEY); monkeys]);
            script.extend([card(id::WATCHTOWER), Choice::Mode(0)]);
            let end = scene_until(g, &script, 3);
            assert_eq!(held(&end, Loc::Trash, id::HORSE), 1);
        }
    }

    /// A Throne Room that a Procession trashes, and a Crown or a King's Cache that a Crypt takes: the records
    /// follow the repeats that go with them, as the engine's table does.
    #[test]
    fn a_repeater_that_leaves_play_takes_what_it_repeated() {
        for (c, ..) in ACTIONS {
            let piles = ["Procession", "Throne Room", "Laboratory", "Village", c.name()];
            let hand = [id::PROCESSION, id::THRONE_ROOM, c, id::VILLAGE, id::VILLAGE];
            let g = of(&piles, &hand, &[id::VILLAGE, id::COPPER]);
            let script = [id::PROCESSION, id::THRONE_ROOM, c, id::VILLAGE, id::VILLAGE, id::VILLAGE];
            let end = scene_until(g, &script.map(card), 7);
            assert_eq!(held(&end, Loc::Trash, id::THRONE_ROOM), 1, "{c:?}");
        }
        for (c, by, gained) in [
            (id::ABUNDANCE, id::CROWN, id::VILLAGE),
            (id::ABUNDANCE, id::KINGS_CACHE, id::VILLAGE),
            (id::SECLUDED_SHRINE, id::CROWN, id::SILVER),
        ] {
            let g = of(&["Crypt", by.name(), c.name(), "Village"], &[by, c, id::CRYPT], &[id::VILLAGE]);
            let [by, c, gained, crypt] = [by, c, gained, id::CRYPT].map(card);
            scene_until(g, &[by, c, crypt, by, Choice::Mode(0), gained, Choice::Mode(0), gained], 7);
        }
    }

    /// The Ruins of a Cultist played under one's own Monkey: the third card drawn is the Monkey's.
    #[test]
    fn a_monkey_that_draws_at_the_ruins_of_a_cultist() {
        for monkey in [true, false] {
            let hand = [id::VILLAGE, if monkey { id::MONKEY } else { id::VILLAGE }, id::CULTIST];
            let mut g = of(&["Monkey", "Cultist", "Village"], &hand, &[]);
            g.arrange(P0, &hand, &DEEP, &[], &[]);
            let end = scene_until(g, &hand.map(card), 2);
            assert_eq!(held(&end, Loc::Discard(P1), id::CURSE), 0);
        }
    }

    /// "Play all" goes on with the Copper that a Rats draws, trashed by Sewers at the Silver a Corsair took.
    #[test]
    fn a_copper_drawn_while_all_treasures_are_played() {
        let both = [id::SILVER, id::RATS, id::GOLD];
        let hands = [(&both[..2], None), (&[id::SILVER, id::RATS, id::COPPER], None)];
        for (hand, trashed) in hands.into_iter().chain([(&both[..], Some(id::RATS)), (&both, Some(id::GOLD))]) {
            for landscapes in [&["Sewers"][..], &["Sewers", "Tomb"]] {
                let mut g = Game::traits(&["Corsair", "Rats"], landscapes, &[]);
                g.arrange(P0, &[id::CORSAIR], &DEEP, &[], &[]);
                g.arrange(P1, hand, &DEEP, &[], &[]);
                g.own(P1, id::SEWERS);
                let mut script = vec![card(id::CORSAIR), Choice::Mode(0), card(id::SEWERS)];
                script.extend(trashed.map(card));
                scene_until(g, &script, 4);
            }
        }
    }

    /// What one step holds of the plays that attack and of the purchase under a Haunted Woods.
    #[test]
    fn a_purchase_under_haunted_woods_and_a_silver_under_corsair() {
        let hand = [id::SILVER, id::GOLD, id::ESTATE, id::COPPER];
        for by in [id::HAUNTED_WOODS, id::CORSAIR] {
            let g = of(&["Haunted Woods", "Corsair", "Throne Room"], &[id::THRONE_ROOM, by], &hand);
            scene_until(g, &[id::THRONE_ROOM, by, id::SILVER, id::GOLD, id::SILVER].map(card), 4);
        }
        let g = of(&["Haunted Woods"], &[id::HAUNTED_WOODS], &hand);
        scene(g, &[card(id::HAUNTED_WOODS)]);
    }
}

/// Games of the pool of these cards.
#[test]
fn selfcheck_runs_clean_with_these_cards() {
    for agent in [Agent::Uniform, Agent::Greedy] {
        let r = run(&Config { games: 300, seed: 81, agent, turn_cap: 400, pool: &LASTING_B_POOL });
        assert_eq!(r.failures(), 0, "{r}");
    }
}
