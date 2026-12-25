//! Scenes of the cards whose effect outlives the turn: Hireling, Samurai, Abundance, Secluded
//! Shrine, Monkey, Guardian, Haunted Woods, Corsair, Frigate and Road Network.

use super::kit::*;
use super::{run, Agent, Config, LASTING_B_POOL};
use crate::setup::Kingdom;

const COPPERS: [CardId; 10] = [id::COPPER; 10];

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
        g.step(card(id::SILVER));
        assert_eq!(hand(&g, P0), before + 1);
        g.next_turn();
        g.next_turn();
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

