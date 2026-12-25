//! The Coffers and Villagers of the ten cards of Renaissance and Guilds, counted for
//! `TokenRecord` from the choices and the public log, apart from the engine's counters
//! (`docs/rules/cards/renaissance.md`, `cornucopia_guilds.md`).

use crate::decision::{Choice, Decision};
use crate::ids::{id, CardId, Cost, Types};
use crate::state::State;
use crate::turn::TurnKind;
use crate::view::Verb;
use crate::zones::Loc;

/// The cards that give or return a token.
pub(super) const CARDS: [CardId; 9] = [
    id::CANDLESTICK_MAKER,
    id::PLAZA,
    id::BUTCHER,
    id::LACKEYS,
    id::SPICES,
    id::SILK_MERCHANT,
    id::RECRUITER,
    id::SCULPTOR,
    id::VILLAIN,
];

/// The Coffers and Villagers the answer `c` to the question `d` of `by` gives, or takes back, the
/// player who decides it under the rules. `named`: the types and the cost the chosen card had when
/// it was asked, in a turn of kind `turn`.
pub(super) fn chosen(d: Decision, by: CardId, c: Choice, named: Option<(Types, Cost)>, turn: TurnKind) -> (i64, i64) {
    match (by, d.kind.step, c) {
        (id::PLAZA, 0, Choice::Card(_)) => (1, 0),
        // Butcher's number, one at a time.
        (id::BUTCHER, 1, Choice::Mode(1)) => (-1, 0),
        (id::RECRUITER, 0, Choice::Card(_)) => (0, named.map_or(0, |(_, cost)| i64::from(cost.coins))),
        // What a possessor gains instead brings nothing.
        (id::SCULPTOR, 0, Choice::Card(_)) => {
            let treasure = named.is_some_and(|(types, _)| types.has(Types::TREASURE));
            (0, i64::from(treasure && turn != TurnKind::Possessed))
        }
        _ => (0, 0),
    }
}

/// The Coffers and Villagers the gain or trash of `cards` gives the player who made it. A card a
/// window moved on was trashed when the trash then holds more of it than before the step.
pub(super) fn moved(before: &State, s: &State, verb: Verb, cards: &[CardId]) -> (i64, i64) {
    let gain = matches!(verb, Verb::Gain | Verb::GainFromTrash);
    let trash = matches!(verb, Verb::Trash | Verb::TrashFromDeck | Verb::TrashTogether | Verb::TrashThis);
    let mut got = (0, 0);
    for &card in cards {
        let taken = verb == Verb::TakeMoved
            && s.slot_of(card).is_some_and(|k| s.count(Loc::Trash, k) > before.count(Loc::Trash, k));
        let (coffers, villagers) = match card {
            id::LACKEYS if gain => (0, 2),
            id::SPICES if gain => (2, 0),
            id::SILK_MERCHANT if gain || trash || taken => (1, 1),
            _ => continue,
        };
        got = (got.0 + coffers, got.1 + villagers);
    }
    got
}

#[cfg(test)]
mod tests {
    use super::super::tokens::TokenRecord;
    use super::super::TrashRecord;
    use crate::decision::{Asker, Choice};
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const SPEND: Choice = Choice::SPEND_COFFERS;
    const NO: Choice = Choice::Mode(0);
    const ONE: Choice = Choice::Mode(1);

    fn held(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn tokens(g: &Game, p: Player) -> (u16, u16) {
        let (coffers, villagers, _) = g.tokens(p);
        (coffers, villagers)
    }

    /// The steps of `script` under the token record, which finds nothing.
    fn counted(g: &mut Game, script: &[Choice]) {
        use crate::frame::Steps;
        use crate::view::{Journal, Watched};
        let mut r = TokenRecord::of(&g.s);
        r.hold(P0, g.tokens(P0).0.into());
        r.hold(P1, g.tokens(P1).0.into());
        for &c in script {
            let before = g.s;
            let d = before.decision().expect("in progress");
            let mut steps = Steps::measuring();
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            g.s.step_with(c, &mut watched, &mut steps).expect("a legal choice");
            g.rng = watched.inner;
            let log = watched.journal.in_order_seen_by(P0);
            r.read(&before, &g.s, d, c, &log, None, &mut TrashRecord::default(), 0);
            steps.take_auto().iter().for_each(|a| r.auto(a));
            assert_eq!(r.differs(&before, &g.s, 0), None, "{c:?}");
        }
    }

    #[test]
    fn candlestick_maker_gives_an_action_a_buy_and_a_coffers_twice_under_throne_room() {
        let piles = ["Candlestick Maker", "Throne Room"];
        let mut g = held(&piles, &[id::CANDLESTICK_MAKER], &[]);
        counted(&mut g, &[card(id::CANDLESTICK_MAKER)]);
        assert_eq!((g.actions(), g.buys(), tokens(&g, P0)), (1, 2, (1, 0)));
        let mut g = held(&piles, &[id::THRONE_ROOM, id::CANDLESTICK_MAKER], &[]);
        counted(&mut g, &[card(id::THRONE_ROOM), card(id::CANDLESTICK_MAKER)]);
        assert_eq!((g.actions(), g.buys(), tokens(&g, P0)), (2, 3, (2, 0)));
    }

    /// `docs/rules/cards/renaissance.md`: the tokens of a possessed turn are the possessed
    /// player's.
    #[test]
    fn a_possessed_players_play_gives_the_tokens_to_that_player() {
        let mut g = possessed(&["Candlestick Maker"], &[id::CANDLESTICK_MAKER], &[]);
        g.play(id::CANDLESTICK_MAKER);
        assert_eq!((tokens(&g, P0), tokens(&g, P1)), ((0, 0), (1, 0)));
    }

    #[test]
    fn the_mouses_card_gives_its_tokens_and_the_card_played_with_it_none() {
        let mut g = Game::mouse(&["Smithy"], "Candlestick Maker", Rules::default(), 5);
        g.arrange(P0, &[id::SMITHY], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        counted(&mut g, &[card(id::SMITHY), card(id::WAY_OF_THE_MOUSE)]);
        assert_eq!(tokens(&g, P0), (1, 0));
    }

    #[test]
    fn plaza_discards_a_treasure_it_may_have_just_drawn_for_a_coffers() {
        let piles = ["Plaza", "Throne Room"];
        let mut g = held(&piles, &[id::PLAZA, id::ESTATE], &[id::GOLD, id::ESTATE]);
        counted(&mut g, &[card(id::PLAZA)]);
        assert_eq!(g.actions(), 2);
        assert_eq!(g.legal(), vec![Choice::Stop, card(id::GOLD)]);
        counted(&mut g, &[card(id::GOLD)]);
        assert_eq!((tokens(&g, P0), g.top_of_discard(P0)), ((1, 0), Some(id::GOLD)));
        let mut g = held(&piles, &[id::PLAZA, id::COPPER], &[id::ESTATE]);
        g.play(id::PLAZA);
        counted(&mut g, &[Choice::Stop]);
        assert_eq!((tokens(&g, P0), g.count(Loc::Hand(P0), id::COPPER)), ((0, 0), 1));
    }

    #[test]
    fn plaza_with_no_treasure_and_nothing_to_draw_asks_nothing() {
        let mut g = held(&["Plaza"], &[id::PLAZA, id::ESTATE], &[]);
        g.play(id::PLAZA);
        assert!(g.asks().is_none_or(|a| a.1 != Asker::Card(id::PLAZA)));
        assert_eq!((g.actions(), tokens(&g, P0)), (2, (0, 0)));
    }

    const BUTCHER: [&str; 4] = ["Butcher", "Familiar", "Throne Room", "Smithy"];

    /// CornucopiaGuilds-2024 p.3, p.4: the two Coffers just got count, a returned one is no coin.
    #[test]
    fn butcher_returns_coffers_one_at_a_time_for_no_coin_and_gains_up_to_the_sum() {
        let mut g = held(&BUTCHER, &[id::BUTCHER, id::ESTATE], &[]);
        counted(&mut g, &[card(id::BUTCHER), card(id::ESTATE)]);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::BUTCHER), 1)));
        assert_eq!(g.legal(), vec![NO, ONE, SPEND]);
        counted(&mut g, &[ONE, ONE]);
        assert_eq!((g.coins(), tokens(&g, P0)), (0, (0, 0)));
        assert!(g.legal().contains(&card(id::SILVER)) && g.legal().contains(&card(id::SMITHY)));
        assert!(!g.legal().contains(&card(id::GOLD)) && !g.legal().contains(&card(id::DUCHY)));
        counted(&mut g, &[card(id::SMITHY)]);
        assert_eq!(g.top_of_discard(P0), Some(id::SMITHY));
    }

    /// The ordinary spend is beside the number, before it, between two and after it.
    #[test]
    fn butcher_and_the_ordinary_spend_go_in_either_order() {
        let mut g = held(&BUTCHER, &[id::BUTCHER, id::ESTATE], &[]);
        g.set_tokens(P0, 1, 0, 0);
        counted(&mut g, &[card(id::BUTCHER), card(id::ESTATE), SPEND, ONE, SPEND]);
        assert_eq!((g.coins(), tokens(&g, P0)), (2, (0, 0)));
        assert!(g.legal().contains(&card(id::SILVER)) && !g.legal().contains(&card(id::SMITHY)));
        let mut g = held(&BUTCHER, &[id::BUTCHER, id::ESTATE], &[]);
        counted(&mut g, &[card(id::BUTCHER), card(id::ESTATE), NO]);
        assert!(!g.legal().contains(&card(id::SMITHY)));
        counted(&mut g, &[SPEND, card(id::ESTATE)]);
        assert_eq!((g.coins(), tokens(&g, P0)), (1, (1, 0)));
    }

    #[test]
    fn butcher_keeps_a_potion_in_the_limit() {
        let mut g = held(&BUTCHER, &[id::BUTCHER, id::FAMILIAR], &[]);
        counted(&mut g, &[card(id::BUTCHER), card(id::FAMILIAR), NO]);
        assert!(g.legal().contains(&card(id::FAMILIAR)) && g.legal().contains(&card(id::SILVER)));
    }

    #[test]
    fn butcher_with_no_card_or_none_trashed_only_gives_two_coffers() {
        let mut g = held(&BUTCHER, &[id::BUTCHER], &[]);
        counted(&mut g, &[card(id::BUTCHER)]);
        // Only declining is left, asked because a Coffers can be spent beside it.
        assert_eq!(g.legal(), vec![Choice::Stop, SPEND]);
        counted(&mut g, &[Choice::Stop]);
        assert_eq!((g.asks().map(|a| a.1), tokens(&g, P0)), (Some(Asker::Turn(Phase::Action)), (2, 0)));
        let mut g = held(&BUTCHER, &[id::BUTCHER, id::ESTATE], &[]);
        counted(&mut g, &[card(id::BUTCHER), Choice::Stop]);
        assert_eq!((tokens(&g, P0), g.count(Loc::Hand(P0), id::ESTATE)), ((2, 0), 1));
    }

    /// The possessor decides; the tokens are the possessed player's and the gain the possessor's.
    #[test]
    fn butcher_in_a_possessed_turn_returns_the_possessed_players_coffers() {
        let mut g = possessed(&BUTCHER, &[id::BUTCHER, id::ESTATE], &[]);
        g.play(id::BUTCHER);
        g.step(card(id::ESTATE));
        assert_eq!(g.actor(), Some(P0));
        g.step(ONE);
        g.step(NO);
        g.step(card(id::SILVER));
        assert_eq!((tokens(&g, P1), g.top_of_discard(P0)), ((1, 0), Some(id::SILVER)));
    }

    const GAINS: [&str; 6] = ["Lackeys", "Spices", "Silk Merchant", "Workshop", "Remodel", "Throne Room"];

    #[test]
    fn lackeys_draws_two_and_gained_gives_two_villagers() {
        let mut g = held(&GAINS, &[id::LACKEYS], &[id::GOLD; 3]);
        counted(&mut g, &[card(id::LACKEYS)]);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), tokens(&g, P0)), (2, (0, 0)));
        let mut g = held(&GAINS, &[id::WORKSHOP], &[]);
        counted(&mut g, &[card(id::WORKSHOP), card(id::LACKEYS)]);
        assert_eq!(tokens(&g, P0), (0, 2));
    }

    #[test]
    fn spices_gives_two_coins_and_a_buy_and_gained_two_coffers() {
        let mut g = held(&GAINS, &[id::SPICES], &[]);
        g.until(P0, Phase::Treasure);
        g.step(card(id::SPICES));
        assert_eq!((g.coins(), g.buys(), tokens(&g, P0)), (2, 2, (0, 0)));
        let mut g = held(&GAINS, &[id::REMODEL, id::SILK_MERCHANT, id::ESTATE], &[]);
        counted(&mut g, &[card(id::REMODEL), card(id::SILK_MERCHANT), card(id::SPICES), card(id::SPICES)]);
        assert_eq!(tokens(&g, P0), (3, 1));
    }

    #[test]
    fn silk_merchant_draws_two_with_a_buy_and_pays_at_a_gain_and_at_a_trash() {
        let mut g = held(&GAINS, &[id::SILK_MERCHANT], &[id::GOLD; 3]);
        counted(&mut g, &[card(id::SILK_MERCHANT)]);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.buys(), tokens(&g, P0)), (2, 2, (0, 0)));
        let mut g = held(&GAINS, &[id::WORKSHOP], &[]);
        counted(&mut g, &[card(id::WORKSHOP), card(id::SILK_MERCHANT)]);
        assert_eq!(tokens(&g, P0), (1, 1));
        let mut g = held(&["Silk Merchant", "Chapel"], &[id::CHAPEL, id::SILK_MERCHANT], &[]);
        counted(&mut g, &[card(id::CHAPEL), card(id::SILK_MERCHANT)]);
        assert_eq!(tokens(&g, P0), (1, 1));
    }

    /// Dominion-Renaissance-Rules p.7: the trasher is paid, in the other player's turn too.
    #[test]
    fn a_silk_merchant_trashed_by_an_attack_pays_its_owner() {
        let mut g = held(&["Silk Merchant", "Swindler", "Smithy"], &[id::SWINDLER], &[]);
        g.arrange(P1, &[], &[id::SILK_MERCHANT], &[], &[]);
        counted(&mut g, &[card(id::SWINDLER), card(id::SMITHY)]);
        assert_eq!((tokens(&g, P0), tokens(&g, P1)), ((0, 0), (1, 1)));
    }

    #[test]
    fn recruiter_draws_two_and_each_coin_of_the_trashed_card_is_a_villager() {
        let piles = ["Recruiter", "Familiar", "Bridge", "Throne Room"];
        for (trashed, n) in [(id::SILVER, 3), (id::COPPER, 0), (id::FAMILIAR, 3)] {
            let mut g = held(&piles, &[id::RECRUITER], &[trashed, id::ESTATE]);
            counted(&mut g, &[card(id::RECRUITER), card(trashed)]);
            assert_eq!((tokens(&g, P0), g.count(Loc::Hand(P0), id::ESTATE)), ((0, n), 1), "{trashed:?}");
        }
        let mut g = held(&piles, &[id::BRIDGE, id::RECRUITER, id::SILVER, id::ESTATE], &[]);
        g.set_actions(2);
        counted(&mut g, &[card(id::BRIDGE), card(id::RECRUITER), card(id::SILVER)]);
        assert_eq!(tokens(&g, P0), (0, 2));
        let mut g = held(&piles, &[id::RECRUITER], &[]);
        counted(&mut g, &[card(id::RECRUITER)]);
        assert_eq!((g.past_actions(), tokens(&g, P0)), (true, (0, 0)));
    }

    #[test]
    fn sculptor_gains_to_the_hand_and_a_treasure_brings_a_villager() {
        let piles = ["Sculptor", "Throne Room"];
        for (gained, n) in [(id::SILVER, 1), (id::ESTATE, 0)] {
            let mut g = held(&piles, &[id::SCULPTOR], &[]);
            counted(&mut g, &[card(id::SCULPTOR), card(gained)]);
            assert_eq!((g.count(Loc::Hand(P0), gained), tokens(&g, P0)), (1, (0, n)), "{gained:?}");
        }
        let mut g = held(&piles, &[id::THRONE_ROOM, id::SCULPTOR], &[]);
        counted(&mut g, &[card(id::THRONE_ROOM), card(id::SCULPTOR), card(id::SILVER), card(id::COPPER)]);
        assert_eq!(tokens(&g, P0), (0, 2));
    }

    #[test]
    fn sculptor_cannot_gain_over_four_coins() {
        let mut g = held(&["Sculptor"], &[id::SCULPTOR], &[]);
        g.play(id::SCULPTOR);
        assert!(g.legal().contains(&card(id::SILVER)) && !g.legal().contains(&card(id::DUCHY)));
    }

    /// The Silver that Watchtower takes away was gained all the same.
    #[test]
    fn sculptor_reads_what_was_gained_after_watchtower_moved_it() {
        let mut g = held(&["Sculptor", "Watchtower"], &[id::SCULPTOR, id::WATCHTOWER], &[]);
        g.play(id::SCULPTOR);
        g.step(card(id::SILVER));
        while g.asks() != Some((P0, Asker::Turn(Phase::Action), 0)) {
            let legal = g.legal();
            g.step(*legal.iter().rfind(|&&c| c != Choice::Stop).expect("a way on"));
        }
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), tokens(&g, P0)), (0, (0, 1)));
    }

    /// Alchemy, Possession 7 and 8: the possessor gains, and nothing that reads the card happens.
    #[test]
    fn sculptor_in_a_possessed_turn_brings_no_villager() {
        let mut g = possessed(&["Sculptor"], &[id::SCULPTOR], &[]);
        g.play(id::SCULPTOR);
        g.step(card(id::SILVER));
        assert_eq!((tokens(&g, P0), tokens(&g, P1)), ((0, 0), (0, 0)));
        assert_eq!(g.count(Loc::Hand(P1), id::SILVER), 0);
    }

    const VILLAIN: [&str; 4] = ["Villain", "Moat", "Familiar", "Throne Room"];

    fn villain(victim: &[CardId]) -> Game {
        let mut g = Game::new(&VILLAIN);
        g.arrange(P0, &[id::VILLAIN], &[], &[], &[]);
        g.arrange(P1, victim, &[], &[], &[]);
        g.action_phase();
        g
    }

    #[test]
    fn villain_makes_a_hand_of_five_discard_a_card_of_two_coins_or_more() {
        let mut g = villain(&[id::ESTATE, id::SILVER, id::COPPER, id::COPPER, id::COPPER]);
        counted(&mut g, &[card(id::VILLAIN)]);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::VILLAIN), 1)));
        assert_eq!(g.legal(), vec![card(id::SILVER), card(id::ESTATE)]);
        counted(&mut g, &[card(id::ESTATE)]);
        assert_eq!((tokens(&g, P0), g.top_of_discard(P1), g.size(Loc::Hand(P1))), ((2, 0), Some(id::ESTATE), 4));
    }

    #[test]
    fn villain_shows_a_hand_of_five_with_no_such_card_and_leaves_four_alone() {
        let mut g = villain(&[id::COPPER; 5]);
        g.play(id::VILLAIN);
        assert_eq!((g.seen(P0, Loc::Hand(P1), id::COPPER), g.size(Loc::Hand(P1))), (5, 5));
        let mut g = villain(&[id::SILVER; 4]);
        g.play(id::VILLAIN);
        assert_eq!((g.known(P0, Loc::Hand(P1)), g.size(Loc::Hand(P1)), tokens(&g, P0)), (0, 4, (2, 0)));
    }

    #[test]
    fn moat_stops_the_discard_and_not_the_two_coffers() {
        let mut g = villain(&[id::MOAT, id::SILVER, id::SILVER, id::SILVER, id::SILVER]);
        g.play(id::VILLAIN);
        g.step(card(id::MOAT));
        while g.asks().is_some_and(|a| !matches!(a.1, Asker::Turn(_))) {
            g.step(Choice::Stop);
        }
        assert_eq!((g.size(Loc::Hand(P1)), tokens(&g, P0)), (5, (2, 0)));
    }

    /// What the attacker does not see of the victim's hand stays unseen through the discard.
    #[test]
    fn villains_discard_tells_the_attacker_only_the_discarded_card() {
        let two = worlds(&VILLAIN, id::ESTATE, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::VILLAIN], &[], &[], &[]);
            g.arrange(P1, &[id::DUCHY, x, id::COPPER, id::COPPER, id::COPPER], &[y], &[], &[]);
            g.action_phase();
        });
        let [a, b] = two.map(|mut g| {
            g.play(id::VILLAIN);
            (g.log_of_choice(card(id::DUCHY), P0), {
                g.step(card(id::DUCHY));
                g.s.observe(P0)
            })
        });
        assert_eq!(a, b);
    }

    #[test]
    fn recruiters_two_drawn_cards_are_the_owners_alone() {
        let two = worlds(&["Recruiter"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::RECRUITER], &[x, id::ESTATE, y], &[], &[]);
            g.action_phase();
        });
        let [a, b] = two.map(|mut g| {
            let log = g.log_of_choice(card(id::RECRUITER), P1);
            g.play(id::RECRUITER);
            (log, g.s.observe(P1))
        });
        assert_eq!(a, b);
    }

    /// The gained card goes to the hand in the open; the rest of the hand stays the owner's.
    #[test]
    fn sculptors_gain_to_the_hand_shows_the_gained_card_and_no_other() {
        let two = worlds(&["Sculptor"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::SCULPTOR, x], &[y], &[], &[]);
            g.action_phase();
            g.play(id::SCULPTOR);
        });
        let [a, b] = two.map(|mut g| {
            g.step(card(id::ESTATE));
            assert_eq!(g.seen(P1, Loc::Hand(P0), id::ESTATE), 1);
            g.s.observe(P1)
        });
        assert_eq!(a, b);
    }

    const PRIEST: [&str; 4] = ["Priest", "Chapel", "Throne Room", "Acting Troupe"];

    #[test]
    fn priest_gives_two_coins_and_two_for_each_later_trash_and_none_for_its_own() {
        let hand = [id::PRIEST, id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE];
        let mut g = held(&PRIEST, &hand, &[]);
        g.set_actions(2);
        g.play(id::PRIEST);
        g.step(card(id::ESTATE));
        assert_eq!(g.coins(), 2);
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        g.close(id::CHAPEL);
        assert_eq!(g.coins(), 6);
    }

    /// Dominion-Renaissance-Rules p.6: two plays stack; two Coppers trashed give six in all.
    #[test]
    fn a_throne_roomed_priest_adds_the_first_play_to_the_second_trash() {
        let hand = [id::THRONE_ROOM, id::PRIEST, id::ACTING_TROUPE, id::COPPER, id::COPPER, id::ESTATE];
        let mut g = held(&PRIEST, &hand, &[]);
        g.play(id::THRONE_ROOM);
        g.play(id::PRIEST);
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        assert_eq!(g.coins(), 6);
    }

    /// p.6: listening starts with nothing to trash, and hears a trash from the Supply.
    #[test]
    fn priest_with_an_empty_hand_still_listens_to_a_trash_from_the_supply() {
        let k = Kingdom::from_names(&["Priest"], &["Salt the Earth"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 3);
        g.arrange(P0, &[id::PRIEST], &[], &[], &[]);
        g.action_phase();
        g.play(id::PRIEST);
        g.add_coins(2);
        g.set_buys(2);
        g.until(P0, Phase::Buy);
        g.step(card(id::SALT_THE_EARTH));
        g.step(card(id::ESTATE));
        assert_eq!(g.coins(), 2);
    }

    /// p.6: the Sewers trash of this play's own trash comes before this play listens.
    #[test]
    fn a_sewers_trash_of_priests_own_trash_is_not_counted_and_a_later_one_is() {
        let mut g =
            Game::of(Kingdom::from_names(&["Priest", "Chapel"], &["Sewers"]).expect("a kingdom"), Rules::default(), 3);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::PRIEST, id::ESTATE, id::COPPER, id::COPPER, id::CHAPEL], &[], &[], &[]);
        g.set_actions(2);
        g.action_phase();
        g.set_actions(2);
        g.play(id::PRIEST);
        g.step(card(id::ESTATE));
        g.step(card(id::SEWERS));
        g.step(card(id::COPPER));
        assert_eq!(g.coins(), 2);
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.close(id::CHAPEL);
        assert_eq!(g.coins(), 4);
    }
    /// Under Bridge an Estate costs one coin: Villain leaves it, and Butcher, Recruiter and
    /// Sculptor read the costs as they are.
    #[test]
    fn costs_are_read_as_lowered_by_bridge() {
        let piles = ["Villain", "Bridge", "Butcher", "Sculptor"];
        let mut g = held(&piles, &[id::BRIDGE, id::VILLAIN], &[]);
        g.arrange(P1, &[id::ESTATE, id::ESTATE, id::ESTATE, id::COPPER, id::SILVER], &[], &[], &[]);
        g.set_actions(2);
        g.play(id::BRIDGE);
        g.play(id::VILLAIN);
        // Silver alone can go, so nothing is asked.
        assert_eq!((g.size(Loc::Hand(P1)), g.top_of_discard(P1)), (4, Some(id::SILVER)));
        let mut g = held(&piles, &[id::BRIDGE, id::BUTCHER, id::ESTATE], &[]);
        g.set_actions(2);
        counted(&mut g, &[card(id::BRIDGE), card(id::BUTCHER), card(id::ESTATE), NO]);
        assert!(g.legal().contains(&card(id::ESTATE)) && !g.legal().contains(&card(id::SILVER)));
        let mut g = held(&piles, &[id::BRIDGE, id::SCULPTOR], &[]);
        g.set_actions(2);
        g.play(id::BRIDGE);
        g.play(id::SCULPTOR);
        assert!(g.legal().contains(&card(id::DUCHY)));
    }

    /// Butcher's number is asked after all its trash sets off, a Sewers trash among them.
    #[test]
    fn butchers_number_waits_for_the_sewers_trash() {
        let k = Kingdom::from_names(&["Butcher"], &["Sewers"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 3);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::BUTCHER, id::ESTATE, id::COPPER, id::CURSE], &[], &[], &[]);
        g.action_phase();
        counted(&mut g, &[card(id::BUTCHER), card(id::ESTATE)]);
        assert!(matches!(g.asks(), Some((P0, Asker::Turn(_) | Asker::Card(id::SEWERS), _))), "{:?}", g.asks());
    }

    /// An Estate that Inheritance made a Candlestick Maker gives its Coffers.
    #[test]
    fn an_inherited_estate_gives_the_tokens_of_its_card() {
        let k = Kingdom::from_names(&["Candlestick Maker"], &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 3);
        g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
        g.step(card(id::INHERITANCE));
        while g.turn().0 != P1 {
            g.next_turn();
        }
        g.arrange(P0, &[id::ESTATE], &[], &[], &[]);
        g.next_turn();
        g.action_phase();
        let held = g.tokens(P0).0;
        counted(&mut g, &[card(id::ESTATE)]);
        assert_eq!(g.tokens(P0).0, held + 1);
    }
}
