//! One more Buy; the player picks one of the three Boons dealt face up for Druid at setup and
//! receives it. The Boon stays with Druid afterwards, even one that is normally kept until
//! Clean-up (Dominion-Nocturne-Rules p.3, p.6).

use crate::card::prelude::*;

pub(crate) struct Druid;

impl Behavior for Druid {
    const ID: CardId = id::DRUID;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// The Swamp's Gift, one possible Druid Boon, gains from this pile.
    const COMPANIONS: &'static [Companion] = &[Companion::Pile(id::WILL_O_WISP)];
}

fn play(h: Hook<'_, Druid>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.ask(ChooseBoon { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ChooseBoon {
    owner: Player,
}

impl Decide<Druid> for ChooseBoon {
    type Answer = Boon;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Druid>, boon: Boon) {
        h.plan().receive_druid_boon(self.owner, boon);
    }
}

frames!(Druid => enum Frame {
    ask ChooseBoon(ChooseBoon),
});
holds!(ChooseBoon { owner });

#[cfg(test)]
mod tests {
    use crate::observe::Zone;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const CHOOSE: Asker = Asker::Card(id::DRUID);
    const COPPERS: [CardId; 16] = [id::COPPER; 16];
    /// A hand of Druid and nothing a Boon acts on.
    const PLAIN: [CardId; 5] = [id::DRUID, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE];

    /// P0 holds `hand` over `top`, at its Action decision, and Druid has `three`.
    fn at(mut g: Game, three: [CardId; 3], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        g.deal_boons(three);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// P0 plays Druid from `hand` and receives `boon`.
    fn receives(boon: CardId, hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = at(Game::new(&["Druid"]), with(boon), hand, top, discard);
        g.play(id::DRUID);
        g.step(card(boon));
        g
    }

    /// `boon` and two others.
    fn with(boon: CardId) -> [CardId; 3] {
        let others = [id::THE_SEAS_GIFT, id::THE_FIELDS_GIFT, id::THE_MOUNTAINS_GIFT];
        let mut three = others.into_iter().filter(|&b| b != boon);
        [boon, three.next().expect("two others"), three.next().expect("two others")]
    }

    fn hand(g: &Game) -> u16 {
        g.size(Loc::Hand(P0))
    }

    /// Dominion-Nocturne-Rules p.3, p.6: three of the twelve Boons are dealt face up for Druid,
    /// and both players see the same three; the other nine are the deck. Will-o'-Wisp's 12 cards
    /// lie beside the Supply. A game without Druid has neither. Way of the Mouse's Druid is set
    /// up like one in the kingdom (Dominion-Menagerie-Rules p.14).
    #[test]
    fn setup_deals_three_boons_and_the_wisps_for_a_druid_in_the_kingdom_or_under_the_way() {
        let mut met = std::collections::BTreeSet::new();
        for seed in 0..60 {
            for g in [
                Game::with(&["Druid"], Rules::default(), seed),
                Game::mouse(&["Village"], "Druid", Rules::default(), seed),
            ] {
                let three: Vec<CardId> = g.s.observe(P0).druid_boons().collect();
                assert_eq!(three, g.s.observe(P1).druid_boons().collect::<Vec<_>>());
                assert!(three.len() == 3 && three.windows(2).all(|w| w[0] < w[1]), "{three:?}");
                assert_eq!((g.boon_deck().len(), g.boon_discard().len()), (9, 0));
                assert!(three.iter().all(|b| !g.boon_deck().contains(b)));
                met.extend(three);
                assert_eq!(g.count(Loc::Supply, id::WILL_O_WISP), 12);
                assert!(!g.s.in_supply(g.slot(id::WILL_O_WISP)));
                assert_eq!(g.s.observe(P1).known(Zone::Supply, id::WILL_O_WISP), 12);
            }
        }
        assert_eq!(met.len(), 12, "every Boon can be dealt");
        let g = Game::new(&["Village"]);
        assert_eq!((g.s.observe(P0).druid_boons().count(), g.boon_deck().len()), (0, 0));
        assert_eq!(g.s.slot_of(id::WILL_O_WISP), None);
    }

    /// Dominion-Nocturne-Rules p.6: one more Buy, then one of the three, which must be chosen.
    /// It stays with Druid, whether or not it is of the kind kept in front of a player until
    /// Clean-up, and the other nine never leave their deck.
    #[test]
    fn a_boon_must_be_chosen_and_stays_with_druid() {
        let keeps = [id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT, id::THE_RIVERS_GIFT];
        for three in [keeps, [id::THE_EARTHS_GIFT, id::THE_SEAS_GIFT, id::THE_WINDS_GIFT]] {
            for boon in three {
                let mut g = at(Game::new(&["Druid"]), three, &PLAIN, &COPPERS, &[]);
                let deck = g.boon_deck();
                g.play(id::DRUID);
                assert_eq!((g.asks(), g.buys()), (Some((P0, CHOOSE, 0)), 2));
                assert_eq!(g.legal(), three.map(card), "no Stop");
                g.refused(card(id::THE_SKYS_GIFT));
                g.step(card(boon));
                for _ in 0..2 {
                    let left: Vec<CardId> = g.s.observe(P1).druid_boons().collect();
                    assert_eq!((left, g.boon_deck(), g.boon_discard()), (three.to_vec(), deck.clone(), vec![]));
                    g.next_turn();
                }
            }
        }
    }

    /// Every play of Druid receives again, and each receipt of The Field's Gift and The Forest's
    /// Gift gives its Action or Buy and its coin again: Throne Room's two plays, and one play of
    /// a Reckless Druid (DomPlunder p.8), which also gives its own Buy twice.
    #[test]
    fn each_receipt_gives_its_action_buy_and_coin_again() {
        let three = [id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT, id::THE_SEAS_GIFT];
        for (boon, actions, buys) in [(id::THE_FIELDS_GIFT, 2, 3), (id::THE_FORESTS_GIFT, 0, 5)] {
            let hand_cards = [id::THRONE_ROOM, id::DRUID, id::ESTATE, id::ESTATE, id::ESTATE];
            let mut g = at(Game::new(&["Druid", "Throne Room"]), three, &hand_cards, &COPPERS, &[]);
            g.play(id::THRONE_ROOM);
            g.step(card(id::DRUID));
            g.step(card(boon));
            assert_eq!(g.asks(), Some((P0, CHOOSE, 0)), "the second play chooses anew");
            g.step(card(boon));
            assert_eq!((g.actions(), g.buys(), g.coins(), g.played(id::DRUID)), (actions, buys, 2, 2));

            let mut g = at(Game::traits(&["Druid"], &[], &[("Reckless", "Druid")]), three, &PLAIN, &COPPERS, &[]);
            g.play(id::DRUID);
            g.step(card(boon));
            g.step(card(boon));
            assert_eq!((g.actions(), g.buys(), g.coins(), g.played(id::DRUID)), (actions, buys, 2, 1));
            g.next_turn();
            assert_eq!(g.count(Loc::Supply, id::DRUID), 10, "back in its pile");
        }
    }

    /// Dominion-Nocturne-Rules p.11: the card of The River's Gift is drawn after the hand for the
    /// next turn, once for each receipt, by the receiver only, and hidden from the other player.
    #[test]
    fn the_river_s_gift_draws_after_the_next_hand_once_for_each_receipt() {
        let three = with(id::THE_RIVERS_GIFT);
        let top = [id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::GOLD, id::SILVER, id::DUCHY];
        let hand_cards = [id::THRONE_ROOM, id::DRUID, id::ESTATE, id::ESTATE, id::ESTATE];
        for receipts in 1..=2 {
            let g = Game::with(&["Druid", "Throne Room"], Rules { auto_single: false }, 17);
            let mut g = at(g, three, &hand_cards, &top, &[]);
            g.play(id::THRONE_ROOM);
            g.step(card(id::DRUID));
            g.step(card(id::THE_RIVERS_GIFT));
            g.step(card(if receipts == 2 { id::THE_RIVERS_GIFT } else { id::THE_FIELDS_GIFT }));
            assert_eq!(hand(&g), 3, "nothing is drawn yet");
            to_the_end_window(&mut g, P0);
            for drawn in 0..receipts {
                assert_eq!((hand(&g), g.legal()), (5 + drawn, vec![card(id::THE_RIVERS_GIFT)]));
                assert_eq!(g.count(Loc::Hand(P0), id::GOLD), u8::from(drawn > 0));
                g.step(card(id::THE_RIVERS_GIFT));
            }
            assert_eq!((g.turn().0, hand(&g), g.pending()), (P1, 5 + receipts, 0));
            assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
            g.next_turn();
            g.next_turn();
            assert_eq!(hand(&g), 5, "the next turn draws no more");
        }
    }

    fn to_the_end_window(g: &mut Game, p: Player) {
        for _ in 0..20 {
            if g.asks() == Some((p, Asker::Turn(Phase::Cleanup), 1)) {
                return;
            }
            g.step(Choice::Stop);
        }
        panic!("the end-of-turn window did not ask {p:?}: {:?}", g.asks());
    }

    /// With too few cards the Clean-up shuffles first, and The River's Gift then draws from what
    /// is left, or nothing when nothing is.
    #[test]
    fn the_river_s_gift_draws_what_there_is() {
        for (top, in_hand) in [(&COPPERS[..5], 6), (&COPPERS[..1], 6), (&COPPERS[..0], 5)] {
            let mut g = receives(id::THE_RIVERS_GIFT, &PLAIN, top, &[]);
            g.next_turn();
            assert_eq!(hand(&g), in_hand, "{} cards in the deck", top.len());
        }
    }

    /// The River's Gift belongs to the turn it was received in: with Outpost the extra turn's hand
    /// is three and one, and one received in the extra turn is drawn at that turn's end.
    #[test]
    fn the_river_s_gift_before_and_in_an_outpost_turn() {
        let hand_cards = [id::VILLAGE, id::DRUID, id::OUTPOST, id::ESTATE, id::ESTATE];
        let piles = ["Druid", "Outpost", "Village"];
        let mut g = at(Game::new(&piles), with(id::THE_RIVERS_GIFT), &hand_cards, &COPPERS, &[]);
        g.play(id::VILLAGE);
        g.play(id::DRUID);
        g.step(card(id::THE_RIVERS_GIFT));
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn(), hand(&g)), ((P0, TurnKind::Outpost, 2), 3 + 1));
        g.arrange(P0, &PLAIN, &COPPERS[..12], &[], &[]);
        g.action_phase();
        g.play(id::DRUID);
        g.step(card(id::THE_RIVERS_GIFT));
        g.next_turn();
        assert_eq!((g.turn().0, hand(&g)), (P1, 5 + 1));
    }

    /// P1's turn under Possession, played by P0, with P1's `hand` over `top` and Druid's `three`.
    fn possessed(three: [CardId; 3], theirs: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Druid", "Possession", "Throne Room"]);
        g.deal_boons(three);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
        g.arrange(P1, theirs, top, &[], discard);
        g.hide_discard(P1);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g
    }

    /// Dominion-Alchemy-Rules p.5: the possessor chooses, the possessed player receives. P1 draws,
    /// P0 sees the card and gets what is gained: Silver, Will-o'-Wisp.
    #[test]
    fn under_possession_the_possessor_chooses_and_the_possessed_player_receives() {
        let three = [id::THE_RIVERS_GIFT, id::THE_MOUNTAINS_GIFT, id::THE_SWAMPS_GIFT];
        let top = [id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::GOLD, id::DUCHY];
        for boon in three {
            let mut g = possessed(three, &PLAIN, &top, &[]);
            g.play(id::DRUID);
            assert_eq!((g.asks(), g.actor()), (Some((P1, CHOOSE, 0)), Some(P0)));
            g.step(card(boon));
            let gained = [id::SILVER, id::WILL_O_WISP].map(|c| [P0, P1].map(|p| g.count(Loc::Discard(p), c)));
            let want = |b: CardId| [u8::from(boon == b), 0];
            assert_eq!(gained, [want(id::THE_MOUNTAINS_GIFT), want(id::THE_SWAMPS_GIFT)]);
            g.next_turn();
            let river = u8::from(boon == id::THE_RIVERS_GIFT);
            assert_eq!(g.size(Loc::Hand(P1)), 5 + u16::from(river));
            assert_eq!((g.count(Loc::Hand(P1), id::GOLD), g.seen(P0, Loc::Hand(P1), id::GOLD)), (river, river));
        }
    }

    /// The end of a possessed turn: the return of the trashed cards and the draw of The River's
    /// Gift happen at the same time, and the possessor picks the order (the wiki's page for
    /// Possession). Returned first, the Gold is shuffled into the deck that is drawn from.
    #[test]
    fn the_possessor_orders_the_river_s_gift_and_the_return_of_the_trash() {
        let three = [id::THE_RIVERS_GIFT, id::THE_FLAMES_GIFT, id::THE_FIELDS_GIFT];
        let theirs = [id::THRONE_ROOM, id::DRUID, id::GOLD, id::ESTATE, id::ESTATE];
        let mut g = possessed(three, &theirs, &[id::SILVER; 5], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::DRUID));
        g.step(card(id::THE_FLAMES_GIFT));
        g.step(card(id::GOLD));
        g.step(card(id::THE_RIVERS_GIFT));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::GOLD), 1);
        to_the_end_window(&mut g, P1);
        assert_eq!((g.actor(), g.size(Loc::Hand(P1)), g.size(Loc::Deck(P1))), (Some(P0), 5, 0));
        let both = [card(id::THE_RIVERS_GIFT), card(id::POSSESSION)];
        assert_eq!(g.legal(), both);
        for (first, deck, discard) in [(both[0], 3, 1), (both[1], 4, 0)] {
            let mut g = g;
            g.step(first);
            assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));
            let zones = [Loc::Hand(P1), Loc::Deck(P1), Loc::Discard(P1), Loc::PossessedTrash(P1)];
            assert_eq!(zones.map(|at| g.size(at)), [6, deck, discard, 0], "{first:?}");
            assert_eq!(g.count(Loc::Discard(P1), id::GOLD), discard as u8);
        }
    }

    /// The Earth's Gift: a Treasure from hand, or none; then a Supply card of at most four coins,
    /// which must be gained, and never one from beside the Supply.
    #[test]
    fn the_earth_s_gift_turns_a_treasure_into_a_card_of_four_or_less() {
        let boon = Asker::Card(id::THE_EARTHS_GIFT);
        let hand_cards = [id::DRUID, id::COPPER, id::GOLD, id::ESTATE, id::CURSE];
        let mut g = receives(id::THE_EARTHS_GIFT, &hand_cards, &COPPERS, &[]);
        assert_eq!((g.asks(), g.legal()), (Some((P0, boon, 0)), vec![Choice::Stop, card(id::COPPER), card(id::GOLD)]));
        let mut declined = g;
        declined.step(Choice::Stop);
        assert_eq!((declined.size(Loc::Discard(P0)), hand(&declined)), (0, 4));
        g.step(card(id::GOLD));
        assert_eq!((g.asks(), g.top_of_discard(P0)), (Some((P0, boon, 1)), Some(id::GOLD)));
        let offered = [id::COPPER, id::SILVER, id::ESTATE, id::CURSE, id::DRUID].map(card);
        assert_eq!(g.legal(), offered, "neither Will-o'-Wisp nor Stop, Duchy, Gold or Province");
        g.step(card(id::SILVER));
        assert_eq!((g.top_of_discard(P0), g.size(Loc::Discard(P0))), (Some(id::SILVER), 2));
        let g = receives(id::THE_EARTHS_GIFT, &PLAIN, &COPPERS, &[]);
        assert!(g.past_actions(), "no Treasure to discard");
    }

    /// The Flame's Gift: one card from hand or none. Tomb gives its token for it, and a possessed
    /// player's card comes back.
    #[test]
    fn the_flame_s_gift_may_trash_a_card_from_hand() {
        let k = Kingdom::from_names(&["Druid"], &["Tomb"]).expect("runs");
        let hand_cards = [id::DRUID, id::ESTATE, id::CURSE, id::COPPER, id::COPPER];
        let three = with(id::THE_FLAMES_GIFT);
        let mut g = at(Game::of(k, Rules::default(), 17), three, &hand_cards, &COPPERS, &[]);
        let trash = g.size(Loc::Trash);
        g.play(id::DRUID);
        g.step(card(id::THE_FLAMES_GIFT));
        assert_eq!(g.legal(), [Choice::Stop, card(id::COPPER), card(id::ESTATE), card(id::CURSE)]);
        let mut declined = g;
        declined.step(Choice::Stop);
        assert_eq!((declined.size(Loc::Trash), declined.vp_tokens()), (trash, [0, 0]));
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Trash), g.vp_tokens(), hand(&g)), (trash + 1, [1, 0], 3));

        let mut g = possessed(three, &hand_cards, &COPPERS[..12], &[]);
        let trash = g.size(Loc::Trash);
        g.play(id::DRUID);
        g.step(card(id::THE_FLAMES_GIFT));
        g.step(card(id::CURSE));
        assert_eq!((g.size(Loc::Trash), g.count(Loc::PossessedTrash(P1), id::CURSE)), (trash, 1));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 1);
    }

    /// The Moon's Gift: any card of the discard pile onto the deck, seen by its owner, or none;
    /// nothing with an empty pile. A possessor sees the pile it chooses from.
    #[test]
    fn the_moon_s_gift_may_put_a_discarded_card_onto_the_deck() {
        let mut g = receives(id::THE_MOONS_GIFT, &PLAIN, &COPPERS, &[id::GOLD, id::DUCHY]);
        assert_eq!(g.legal(), [Choice::Stop, card(id::GOLD), card(id::DUCHY)]);
        let mut declined = g;
        declined.step(Choice::Stop);
        assert_eq!(declined.size(Loc::Discard(P0)), 2);
        g.step(card(id::GOLD));
        assert_eq!((g.s.known_top(P0, 0), g.size(Loc::Discard(P0))), (g.s.slot_of(id::GOLD), 1));
        assert!(receives(id::THE_MOONS_GIFT, &PLAIN, &COPPERS, &[]).past_actions(), "an empty pile");

        let mut g = possessed(with(id::THE_MOONS_GIFT), &PLAIN, &COPPERS, &[id::GOLD, id::DUCHY, id::ESTATE]);
        assert_eq!(g.seen(P0, Loc::Discard(P1), id::GOLD), 0);
        g.play(id::DRUID);
        g.step(card(id::THE_MOONS_GIFT));
        assert_eq!(g.seen(P0, Loc::Discard(P1), id::GOLD), 1);
        assert_eq!(g.s.observe(P0).legal(), Some(g.s.legal()));
    }

    /// The Mountain's Gift gains a Silver, and nothing once they are gone; The Sea's Gift draws a
    /// card only its owner sees.
    #[test]
    fn the_mountain_s_gift_gains_a_silver_and_the_sea_s_gift_draws() {
        let g = receives(id::THE_MOUNTAINS_GIFT, &PLAIN, &COPPERS, &[]);
        assert_eq!((g.top_of_discard(P0), g.size(Loc::Discard(P0))), (Some(id::SILVER), 1));
        let mut g = at(Game::new(&["Druid"]), with(id::THE_MOUNTAINS_GIFT), &PLAIN, &COPPERS, &[]);
        g.drain(id::SILVER, 40);
        g.play(id::DRUID);
        g.step(card(id::THE_MOUNTAINS_GIFT));
        assert_eq!(g.size(Loc::Discard(P0)), 0);
        let g = receives(id::THE_SEAS_GIFT, &PLAIN, &[id::GOLD, id::COPPER], &[]);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), hand(&g), g.known(P1, Loc::Hand(P0))), (1, 5, 0));
    }

    /// The Sky's Gift (Dominion-Nocturne-Rules p.11): three cards for a Gold, or no discard at
    /// all; accepted with fewer in hand, all of them go and no Gold comes.
    #[test]
    fn the_sky_s_gift_gives_a_gold_for_three_cards_only() {
        let boon = Asker::Card(id::THE_SKYS_GIFT);
        for (others, golds) in [(4, 1), (3, 1), (2, 0), (1, 0)] {
            let mut g = receives(id::THE_SKYS_GIFT, &PLAIN[..=others], &COPPERS, &[]);
            assert_eq!((g.asks(), g.legal().len()), (Some((P0, boon, 0)), 2));
            let mut declined = g;
            declined.step(Choice::Stop);
            assert_eq!((hand(&declined), declined.size(Loc::Discard(P0))), (others as u16, 0));
            g.step(Choice::Mode(0));
            assert!(g.past_actions(), "Estates alone: the picks answer themselves");
            assert_eq!((hand(&g), g.count(Loc::Discard(P0), id::GOLD)), (others.saturating_sub(3) as u16, golds));
            assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), others.min(3) as u8);
        }
    }

    /// The Sun's Gift: the top four, any of them discarded at once, the rest back in the order
    /// the owner picks. The other player sees the number discarded and one card on top, not the
    /// cards put back.
    #[test]
    fn the_sun_s_gift_discards_some_of_the_top_four_and_orders_the_rest() {
        let boon = Asker::Card(id::THE_SUNS_GIFT);
        let top = [id::COPPER, id::SILVER, id::CURSE, id::GOLD, id::DUCHY];
        let mut g = receives(id::THE_SUNS_GIFT, &PLAIN, &top, &[]);
        assert_eq!((g.asks(), g.legal().len()), (Some((P0, boon, 0)), 5), "four kinds or Stop");
        g.step(card(id::CURSE));
        assert_eq!((g.asks(), g.top_of_discard(P0)), (Some((P0, boon, 2)), Some(id::CURSE)));
        assert_eq!(g.legal(), [id::COPPER, id::SILVER, id::GOLD].map(card), "the Duchy below is no choice");
        g.step(card(id::GOLD));
        g.step(card(id::COPPER));
        assert!(g.past_actions());
        let order = [id::GOLD, id::COPPER, id::SILVER];
        assert_eq!([0, 1, 2].map(|i| g.s.known_top(P0, i)), order.map(|c| g.s.slot_of(c)));
        assert_eq!(g.known(P1, Loc::Deck(P0)), 0);
    }

    /// P1 had seen the top two of the four. Whatever order P0 puts them back in, P1 knows none of
    /// the four after, and cannot tell the orders apart.
    #[test]
    fn the_sun_s_gift_hides_the_order_from_a_player_who_knew_two_of_the_cards() {
        let top = [id::SILVER, id::CURSE, id::GOLD, id::DUCHY];
        let mut g = at(Game::new(&["Druid"]), with(id::THE_SUNS_GIFT), &PLAIN, &top, &[]);
        g.show_top(P0, 2);
        g.play(id::DRUID);
        g.step(card(id::THE_SUNS_GIFT));
        g.step(Choice::Stop);
        let mut ends = vec![g];
        for _ in 0..3 {
            let each = |g: &Game| {
                let after = |&c: &Choice| {
                    let mut g = *g;
                    g.step(c);
                    g
                };
                g.legal().iter().map(after).collect::<Vec<_>>()
            };
            ends = ends.iter().flat_map(each).collect();
        }
        assert_eq!(ends.len(), 24);
        for e in &ends {
            assert!(e.past_actions() && e.known(P1, Loc::Deck(P0)) == 0);
            assert_eq!(e.s.observe(P1), ends[0].s.observe(P1));
        }
    }

    /// The Sun's Gift with fewer than four in the deck shuffles first (Dominion2nd p.8), and with
    /// fewer in all uses those there are.
    #[test]
    fn the_sun_s_gift_with_a_short_deck() {
        for (top, discard, looked) in [(1, 6, 4), (1, 1, 2), (0, 0, 0)] {
            let g = receives(id::THE_SUNS_GIFT, &PLAIN, &COPPERS[..top], &COPPERS[..discard]);
            let g = if looked > 0 { g.every_end(Asker::Card(id::THE_SUNS_GIFT)) } else { vec![g] };
            let mut kept: Vec<u16> = g.iter().map(|g| g.known(P0, Loc::Deck(P0))).collect();
            kept.sort();
            assert_eq!(kept, (0..=looked).collect::<Vec<_>>(), "of the cards looked at, each number stays");
            assert!(g.iter().all(|g| g.past_actions()));
        }
    }

    /// The Swamp's Gift gains a Will-o'-Wisp from beside the Supply, and nothing once the pile is
    /// empty. That pile is no Supply pile: nobody buys from it, a card that gains from the Supply
    /// does not offer it, and empty it is not among the three that end the game.
    #[test]
    fn will_o_wisps_come_from_the_swamp_s_gift_only_and_their_empty_pile_ends_nothing() {
        let mut g = receives(id::THE_SWAMPS_GIFT, &PLAIN, &COPPERS, &[]);
        assert_eq!((g.top_of_discard(P0), g.count(Loc::Supply, id::WILL_O_WISP)), (Some(id::WILL_O_WISP), 11));
        g.until(P0, Phase::Buy);
        assert!(!g.legal().contains(&card(id::WILL_O_WISP)) && g.legal().contains(&card(id::COPPER)));
        g.refused(card(id::WILL_O_WISP));

        let hand_cards = [id::WORKSHOP, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE];
        let mut g = at(Game::new(&["Druid", "Workshop"]), with(id::THE_SWAMPS_GIFT), &hand_cards, &COPPERS, &[]);
        g.play(id::WORKSHOP);
        assert!(!g.legal().contains(&card(id::WILL_O_WISP)) && g.legal().contains(&card(id::DRUID)));

        let mut g = at(Game::new(&["Druid", "Village"]), with(id::THE_SWAMPS_GIFT), &PLAIN, &COPPERS, &[]);
        for (c, n) in [(id::WILL_O_WISP, 12), (id::CURSE, 10), (id::VILLAGE, 10)] {
            g.drain(c, n);
        }
        g.play(id::DRUID);
        g.step(card(id::THE_SWAMPS_GIFT));
        assert_eq!((g.size(Loc::Discard(P0)), g.s.empty_supply_piles()), (0, 2));
        g.next_turn();
        assert!(g.s.decision().is_some() && g.turn().0 == P1, "two empty Supply piles: the game goes on");
        let left = g.count(Loc::Supply, id::DRUID);
        g.drain(id::DRUID, left);
        g.next_turn();
        assert!(g.s.decision().is_none(), "the third ends it");
    }

    /// The Wind's Gift: two cards, then two discarded, or the whole hand when it is smaller.
    #[test]
    fn the_wind_s_gift_draws_two_and_discards_two() {
        for (others, top, left) in [(4, 2, 4), (4, 0, 2), (1, 2, 1), (0, 1, 0), (0, 0, 0)] {
            let mut g = at(Game::new(&["Druid"]), with(id::THE_WINDS_GIFT), &PLAIN[..=others], &COPPERS[..top], &[]);
            g.play(id::DRUID);
            g.step(card(id::THE_WINDS_GIFT));
            let ends = g.every_end(Asker::Card(id::THE_WINDS_GIFT));
            for g in ends {
                let discarded = (others + top).min(2) as u16;
                assert_eq!((hand(&g), g.size(Loc::Discard(P0))), (left, discarded), "{others} over {top}");
            }
        }
        let g = receives(id::THE_WINDS_GIFT, &PLAIN, &[id::GOLD, id::SILVER], &[]);
        assert!(!g.legal().contains(&Choice::Stop), "the discard is no choice");
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
    }

    /// Druid costs 2: Band of Misfits, Overlord and an Estate with Druid under its token play it
    /// where it lies, with the same three Boons. Will-o'-Wisp is in no Supply pile, so none of
    /// them can name it.
    #[test]
    fn cards_that_play_druid_where_it_lies_receive_one_of_the_same_three() {
        let three = with(id::THE_FORESTS_GIFT);
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let hand_cards = [by, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE];
            let piles = ["Druid", "Band of Misfits", "Overlord", "Village"];
            let mut g = at(Game::new(&piles), three, &hand_cards, &COPPERS, &[]);
            g.play(by);
            assert!(!g.legal().contains(&card(id::WILL_O_WISP)));
            g.step(card(id::DRUID));
            assert_eq!(g.asks(), Some((P0, CHOOSE, 0)), "{}", by.name());
            g.step(card(id::THE_FORESTS_GIFT));
            assert_eq!((g.buys(), g.coins(), g.count(Loc::Supply, id::DRUID)), (3, 1, 10));
        }
        let k = Kingdom::from_names(&["Druid", "Smithy"], &["Inheritance"]).expect("runs");
        let seven = [id::GOLD, id::GOLD, id::COPPER, id::ESTATE, id::ESTATE];
        let mut g = at(Game::of(k, Rules::default(), 17), three, &seven, &COPPERS[..8], &[]);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::INHERITANCE));
        assert_eq!(g.legal(), [id::DRUID, id::SMITHY].map(card), "and no Will-o'-Wisp");
        g.step(card(id::DRUID));
        assert_eq!(g.turn().0, P1, "no Buy left: the turn is over");
        g.next_turn();
        g.arrange(P0, &[id::ESTATE, id::COPPER, id::COPPER], &COPPERS[..8], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.asks(), g.legal()), (Some((P0, CHOOSE, 0)), three_sorted(three)));
        g.step(card(id::THE_FORESTS_GIFT));
        assert_eq!((g.buys(), g.coins()), (3, 1));
    }

    fn three_sorted(mut three: [CardId; 3]) -> Vec<Choice> {
        three.sort();
        three.map(card).to_vec()
    }

    /// With Druid set aside for Way of the Mouse, an Action played by the Way receives a Boon; a
    /// Druid of the kingdom played by the Way receives none.
    #[test]
    fn way_of_the_mouse_plays_a_druid_set_aside_or_skips_a_druid_s_boons() {
        let hand_cards = [id::SMITHY, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE];
        let g = Game::mouse(&["Smithy"], "Druid", Rules::default(), 17);
        let mut g = at(g, with(id::THE_SWAMPS_GIFT), &hand_cards, &COPPERS, &[]);
        g.play(id::SMITHY);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.asks(), hand(&g)), (Some((P0, CHOOSE, 0)), 4));
        g.step(card(id::THE_SWAMPS_GIFT));
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::WILL_O_WISP)), (2, 1));

        let g = Game::mouse(&["Druid"], "Village", Rules::default(), 17);
        let mut g = at(g, with(id::THE_SWAMPS_GIFT), &PLAIN, &COPPERS, &[]);
        g.play(id::DRUID);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.buys(), g.actions(), hand(&g)), (1, 2, 5), "a Village, and no Boon");
    }
}
