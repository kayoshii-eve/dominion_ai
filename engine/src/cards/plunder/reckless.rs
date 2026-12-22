//! A Trait. A play of a card from its pile follows the instructions twice, as one play; when
//! such a card is discarded from play, it returns to its pile (DomPlunder p.8, F2). What was never
//! put into play, or leaves play another way, does not return (`docs/rules/cards/plunder.md`).

use crate::card::prelude::*;

pub(crate) struct Reckless;

impl Behavior for Reckless {
    const ID: CardId = id::RECKLESS;
    const TRAIT: Option<TraitRule> = Some(TraitRule { follow: 2, cheaper: 0, return_from_play: true });
}

frames!(Reckless => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const COPPERS: [CardId; 20] = [id::COPPER; 20];

    /// Reckless on `pile`; P0 holds `hand` over Coppers, at its Action decision.
    fn on(pile: &str, piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &[], &[("Reckless", pile)]);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    fn in_play(g: &Game, c: CardId) -> u8 {
        g.count(Loc::InPlay(P0), c)
    }

    /// Where the copies of `c` are: the Supply, P0's discard pile, and in play.
    fn places(g: &Game, c: CardId) -> [u8; 3] {
        [Loc::Supply, Loc::Discard(P0), Loc::InPlay(P0)].map(|at| g.count(at, c))
    }

    /// DomPlunder p.8: one play, one Action, the instructions twice; at Clean-up the card is in
    /// its pile and not in the discard pile, the hand and the other cards are discarded.
    #[test]
    fn smithy_draws_twice_in_one_play_and_returns_to_its_pile() {
        let mut g = on("Smithy", &["Smithy", "Village"], &[id::VILLAGE, id::SMITHY]);
        g.play(id::VILLAGE);
        g.play(id::SMITHY);
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::SMITHY), g.actions()), (1 + 6, 1, 1));
        assert_eq!(places(&g, id::SMITHY), [9, 0, 1]);
        g.next_turn();
        assert_eq!(places(&g, id::SMITHY), [10, 0, 0]);
        assert_eq!(places(&g, id::VILLAGE), [9, 1, 0], "a card of another pile is discarded");
        assert_eq!(g.size(Loc::Discard(P0)), 1 + 7);
    }

    /// With no other card to discard, the discard pile and its top stay as they were.
    #[test]
    fn a_returned_card_is_never_the_top_of_the_discard_pile() {
        let mut g = Game::traits(&["Village"], &[], &[("Reckless", "Village")]);
        g.arrange(P0, &[id::VILLAGE], &[], &[], &[id::GOLD]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD)), (4, 1), "the discard pile was shuffled and drawn");
        let mut g = Game::traits(&["Moat"], &[], &[("Reckless", "Moat")]);
        g.arrange(P0, &[id::MOAT], &[], &[], &[]);
        g.action_phase();
        g.play(id::MOAT);
        assert_eq!(g.size(Loc::Hand(P0)), 0);
        g.next_turn();
        assert_eq!((g.top_of_discard(P0), g.size(Loc::Discard(P0)), g.count(Loc::Supply, id::MOAT)), (None, 0, 10));
    }

    /// The cards of the pile that a player discards from the hand are not discarded from play.
    #[test]
    fn a_card_discarded_from_the_hand_stays_discarded() {
        let mut g = on("Smithy", &["Smithy"], &[id::SMITHY, id::SMITHY]);
        g.play(id::SMITHY);
        g.next_turn();
        assert_eq!(places(&g, id::SMITHY), [9, 1, 0]);
    }

    /// One window for the reactions, before the first time: a Moat shown once stops both. With
    /// no Moat, the victim discards to three, and the second time finds three.
    #[test]
    fn militia_opens_one_window_and_a_moat_stops_both_times() {
        let mut g = on("Militia", &["Militia", "Moat"], &[id::MILITIA]);
        g.arrange(P1, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
        g.play(id::MILITIA);
        let asked = |g: &Game| g.asks().map(|a| a.0);
        assert_eq!(asked(&g), Some(P1));
        let mut shown = g;
        shown.step(card(id::MOAT));
        // The window offers the Moat again until the victim stops.
        while asked(&shown) == Some(P1) {
            shown.step(Choice::Stop);
        }
        assert_eq!((shown.coins(), shown.size(Loc::Hand(P1)), shown.played(id::MILITIA)), (4, 5, 1));
        g.step(Choice::Stop);
        let mut picks = 0;
        while asked(&g) == Some(P1) {
            assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::MILITIA)), "no second window");
            let c = g.legal()[0];
            g.step(c);
            picks += 1;
            assert!(picks < 10);
        }
        assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (4, 3));
    }

    /// Merchant followed twice waits for the first Silver twice.
    #[test]
    fn merchant_gives_two_coins_for_the_first_silver() {
        let mut g = on("Merchant", &["Merchant"], &[id::MERCHANT, id::SILVER, id::SILVER]);
        g.play(id::MERCHANT);
        assert_eq!((g.actions(), g.played(id::MERCHANT)), (2, 1));
        g.until(P0, Phase::Treasure);
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 4);
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 6);
    }

    /// Throne Room on a Reckless Smithy: two plays, each twice.
    #[test]
    fn throne_room_on_a_reckless_card_is_two_plays_of_two() {
        let mut g = on("Smithy", &["Smithy", "Throne Room"], &[id::THRONE_ROOM, id::SMITHY]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SMITHY));
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::SMITHY)), (12, 2));
        g.next_turn();
        assert_eq!((places(&g, id::SMITHY), places(&g, id::THRONE_ROOM)), ([10, 0, 0], [9, 1, 0]));
    }

    /// A Reckless Throne Room chooses twice, and can choose two cards.
    #[test]
    fn a_reckless_throne_room_chooses_twice() {
        let mut g =
            on("Throne Room", &["Smithy", "Throne Room", "Village"], &[id::THRONE_ROOM, id::SMITHY, id::VILLAGE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VILLAGE));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::THRONE_ROOM)), "the second time");
        g.step(card(id::SMITHY));
        assert_eq!((g.played(id::THRONE_ROOM), g.played(id::VILLAGE), g.played(id::SMITHY)), (1, 2, 2));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (4, 2 + 6));
        g.next_turn();
        assert_eq!(places(&g, id::THRONE_ROOM), [10, 0, 0]);
    }

    /// Caravan: two cards and two Actions now, two cards at the start of the next turn; it
    /// returns at the Clean-up of the turn it leaves play.
    #[test]
    fn caravan_draws_twice_now_and_twice_next_turn_then_returns() {
        let mut g = on("Caravan", &["Caravan"], &[id::CARAVAN]);
        g.play(id::CARAVAN);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 2));
        g.next_turn();
        assert_eq!((g.turn().0, places(&g, id::CARAVAN)), (P1, [9, 0, 1]), "it stays");
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), in_play(&g, id::CARAVAN)), (P0, 5 + 2, 1));
        g.next_turn();
        assert_eq!(places(&g, id::CARAVAN), [10, 0, 0]);
    }

    /// Vassal plays the card it turned up: into play from the discard pile, followed twice, and
    /// returned.
    #[test]
    fn vassal_plays_a_reckless_card() {
        let mut g = Game::traits(&["Vassal", "Smithy"], &[], &[("Reckless", "Smithy")]);
        let top: Vec<CardId> = [id::SMITHY].into_iter().chain(COPPERS).collect();
        g.arrange(P0, &[id::VASSAL], &top, &[], &[]);
        g.action_phase();
        g.play(id::VASSAL);
        g.step(card(id::SMITHY));
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::SMITHY), in_play(&g, id::SMITHY)), (6, 1, 1));
        g.next_turn();
        assert_eq!(places(&g, id::SMITHY), [10, 0, 0]);
    }

    /// Ratcatcher moves to the mat the first time and gives its card and Action twice. On the
    /// mat it does not return; called, it is in play and returns at that Clean-up.
    #[test]
    fn ratcatcher_goes_to_the_mat_once_and_returns_after_its_call() {
        let mut g = Game::traits(&["Ratcatcher"], &[], &[("Reckless", "Ratcatcher")]);
        let top: Vec<CardId> = [id::COPPER, id::SILVER].into_iter().cycle().take(20).collect();
        g.arrange(P0, &[id::RATCATCHER], &top, &[], &[]);
        g.action_phase();
        g.play(id::RATCATCHER);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.count(Loc::Tavern(P0), id::RATCATCHER)), (2, 2, 1));
        g.next_turn();
        assert_eq!((g.count(Loc::Tavern(P0), id::RATCATCHER), places(&g, id::RATCATCHER)), (1, [9, 0, 0]));
        g.next_turn();
        let hand = g.size(Loc::Hand(P0));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Start), 1)));
        g.step(card(id::RATCATCHER));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::RATCATCHER)));
        let trashed = g.legal()[0];
        g.step(trashed);
        assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::RATCATCHER)), "a call is not a play: once");
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::RATCATCHER)), (hand - 1, 0));
        assert_eq!(in_play(&g, id::RATCATCHER), 1);
        g.next_turn();
        assert_eq!(places(&g, id::RATCATCHER), [10, 0, 0]);
    }

    /// Royal Carriage replays a Reckless Smithy: a second play, again twice. A Reckless Royal
    /// Carriage gives two Actions, and its call replays once.
    #[test]
    fn royal_carriage_replays_twice_a_reckless_card_and_once_as_one() {
        let called = |pile: &str| {
            let mut g = Game::traits(&["Royal Carriage", "Smithy"], &[], &[("Reckless", pile)]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.arrange(P0, &[id::SMITHY], &COPPERS, &[], &[]);
            g.action_phase();
            g.play(id::SMITHY);
            g.step(card(id::ROYAL_CARRIAGE));
            g
        };
        let mut g = called("Smithy");
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::SMITHY)), (12, 2));
        g.next_turn();
        assert_eq!((places(&g, id::SMITHY), places(&g, id::ROYAL_CARRIAGE)), ([10, 0, 0], [9, 1, 0]));
        let mut g = called("Royal Carriage");
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::SMITHY)), (6, 2));
        g.next_turn();
        assert_eq!((places(&g, id::SMITHY), places(&g, id::ROYAL_CARRIAGE)), ([9, 1, 0], [10, 0, 0]));
        let mut g = on("Royal Carriage", &["Royal Carriage"], &[id::ROYAL_CARRIAGE]);
        g.play(id::ROYAL_CARRIAGE);
        assert_eq!((g.actions(), g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE)), (2, 1));
    }

    /// Outpost followed twice gives one extra turn with a hand of three, and returns at that
    /// turn's Clean-up.
    #[test]
    fn outpost_gives_one_extra_turn_and_returns_after_it() {
        let mut g = Game::traits(&["Outpost"], &[], &[("Reckless", "Outpost")]);
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::OUTPOST], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.size(Loc::Hand(P0))), (P0, TurnKind::Outpost, 3));
        assert_eq!(places(&g, id::OUTPOST), [9, 0, 1]);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));
        assert_eq!((places(&g, id::OUTPOST), g.size(Loc::Hand(P0))), ([10, 0, 0], 5));
        assert_eq!(g.dropped(), 0);
    }

    /// Possession followed twice gives one possessed turn and returns; in that turn the possessed
    /// player's Reckless card returns to its pile as in any turn.
    #[test]
    fn possession_gives_one_turn_and_a_possessed_player_s_card_returns() {
        let mut g = on("Possession", &["Possession"], &[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
        assert_eq!(places(&g, id::POSSESSION), [10, 0, 0]);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));

        let mut g = on("Smithy", &["Possession", "Smithy"], &[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::SMITHY], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        assert_eq!((g.actor(), g.size(Loc::Hand(P1))), (Some(P0), 6));
        g.next_turn();
        assert_eq!((g.count(Loc::Supply, id::SMITHY), g.count(Loc::Discard(P1), id::SMITHY)), (10, 0));
        assert_eq!(g.count(Loc::Discard(P0), id::SMITHY), 0);
    }

    /// Played from the Supply by Band of Misfits or Overlord, the card is followed twice and
    /// never enters play, so nothing returns; the card that played it is discarded. A Reckless
    /// Band of Misfits chooses twice.
    #[test]
    fn a_supply_card_played_in_place_is_followed_twice_and_stays() {
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = on("Smithy", &["Band of Misfits", "Overlord", "Smithy", "Village"], &[by]);
            g.play(by);
            g.step(card(id::SMITHY));
            assert_eq!((g.size(Loc::Hand(P0)), g.played(id::SMITHY)), (6, 1), "{}", by.name());
            assert_eq!(places(&g, id::SMITHY), [10, 0, 0]);
            g.next_turn();
            assert_eq!((places(&g, id::SMITHY), places(&g, by)), ([10, 0, 0], [9, 1, 0]));
        }
        let mut g = on("Band of Misfits", &["Band of Misfits", "Smithy", "Village"], &[id::BAND_OF_MISFITS]);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::VILLAGE));
        g.step(card(id::SMITHY));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1 + 3, 2));
        g.next_turn();
        assert_eq!(places(&g, id::BAND_OF_MISFITS), [10, 0, 0]);
    }

    /// Under the Estate token the card is followed twice; the Estate is discarded, and the
    /// set-aside card stays.
    #[test]
    fn an_estate_plays_a_reckless_heir_twice() {
        let mut g = Game::traits(&["Smithy", "Village"], &["Inheritance"], &[("Reckless", "Smithy")]);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &COPPERS, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::INHERITANCE));
        g.step(card(id::SMITHY));
        while g.turn().0 == P0 {
            g.next_turn();
        }
        g.next_turn();
        g.arrange(P0, &[id::ESTATE], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::SMITHY), g.played(id::ESTATE)), (6, 1, 1));
        g.next_turn();
        assert_eq!((g.count(Loc::Supply, id::SMITHY), g.count(Loc::Discard(P0), id::ESTATE)), (9, 1));
        assert_eq!(g.s.inherited(P0), crate::state::Heir::Bought(Some(g.slot(id::SMITHY))));
    }

    /// The Way replaces both times and is followed once; the card still returns (DomPlunder p.8).
    #[test]
    fn the_way_is_followed_once_and_the_card_returns() {
        let k = Kingdom::from_names(&["Smithy"], &["Way of the Mouse"]).and_then(|k| k.with_mouse("Village"));
        let k = k.and_then(|k| k.with_trait("Reckless", "Smithy")).expect("runs");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::SMITHY], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        let mut own = g;
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 2), "one Village");
        g.next_turn();
        assert_eq!(places(&g, id::SMITHY), [10, 0, 0]);
        own.step(Choice::Stop);
        assert_eq!(own.size(Loc::Hand(P0)), 6, "asked once for the play");
    }

    /// The end condition is read after Clean-up: a pile emptied in the turn and refilled by it is
    /// not empty.
    #[test]
    fn a_pile_emptied_and_refilled_in_one_turn_does_not_end_the_game() {
        let ends = |pile: &str| {
            let mut g = on(pile, &["Smithy", "Village", "Moat"], &[id::SMITHY]);
            for c in [id::SMITHY, id::VILLAGE, id::MOAT] {
                let left = g.count(Loc::Supply, c);
                g.drain(c, left);
            }
            g.play(id::SMITHY);
            assert_eq!(g.s.empty_supply_piles(), 3);
            g.next_turn();
            (g.s.decision().is_none(), g.count(Loc::Supply, id::SMITHY))
        };
        assert_eq!(ends("Smithy"), (false, 1));
        assert_eq!(ends("Village"), (true, 0));
    }
}
