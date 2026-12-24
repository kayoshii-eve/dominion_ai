//! Two points at the end. When its player discards it, save in Clean-up, it may be shown for a Gold
//! (Hinterlands-2022 p.6).

use crate::card::prelude::*;

pub(crate) struct Tunnel;

impl Behavior for Tunnel {
    const ID: CardId = id::TUNNEL;
    const SCORE: Option<ScoreFn> = Some(|_, _| 2);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Discard, live: Live::Moved, optional: true, fire: discarded }];
}

/// It may be shown with no Gold left, for nothing.
fn discarded(h: Hook<'_, Tunnel>, f: Fired) {
    let gold = h.state().slot_of(id::GOLD);
    let mut p = h.plan();
    p.reveal_moved();
    if let Some(gold) = gold {
        p.gain(f.player, gold, GainTo::Discard);
    }
}

frames!(Tunnel => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::chance::Rng;
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 9] =
        ["Tunnel", "Cellar", "Militia", "Rabble", "Watchtower", "Vault", "Library", "Oasis", "Vassal"];
    const TUNNEL: Choice = Choice::Card(id::TUNNEL);
    const WINDOW: Asker = Asker::Turn(Phase::Action);

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    fn golds(g: &Game, p: Player) -> u8 {
        g.count(Loc::Discard(p), id::GOLD)
    }

    #[test]
    fn it_is_worth_two_points() {
        let mut g = ready(&[], &[]);
        g.arrange(P0, &[id::TUNNEL], &[id::TUNNEL], &[], &[id::TUNNEL]);
        assert_eq!(g.vp()[0], 6);
        assert_eq!(g.count(Loc::Supply, id::TUNNEL), 8 - 3);
    }

    /// Hinterlands-2022 p.6: discarded, it may be shown for a Gold, once each time; with no Gold left
    /// it brings none.
    #[test]
    fn discarded_it_may_be_shown_for_a_gold() {
        for left in [30, 0] {
            let mut g = ready(&[id::OASIS, id::TUNNEL], &[id::COPPER]);
            let gold = g.count(Loc::Supply, id::GOLD);
            g.drain(id::GOLD, gold - left.min(gold));
            g.play(id::OASIS);
            g.step(TUNNEL);
            assert_eq!((g.asks(), offered(&g.legal())), (Some((P0, WINDOW, 1)), vec![None, Some("Tunnel")]));
            let mut kept = g;
            kept.step(Choice::Stop);
            g.step(TUNNEL);
            for g in [&kept, &g] {
                assert_ne!(g.asks().map(|a| a.2), Some(1), "once: {:?}", g.asks());
                assert_eq!(g.count(Loc::Discard(P0), id::TUNNEL), 1);
            }
            assert_eq!((golds(&kept, P0), golds(&g, P0)), (0, u8::from(left > 0)));
        }
    }

    /// Hinterlands-2022 p.3: not in Clean-up, and a card gained to the discard pile is not discarded.
    #[test]
    fn clean_up_and_a_gain_are_no_discard() {
        let mut g = ready(&[id::TUNNEL, id::TUNNEL], &[]);
        g.run_steps(&[]);
        g.next_turn();
        assert_eq!((g.turn().0, g.count(Loc::Discard(P0), id::TUNNEL), golds(&g, P0)), (P1, 2, 0));
        let mut g = ready(&[], &[]);
        g.buy_phase(P0, &[id::GOLD]);
        g.set_buys(2);
        let before = golds(&g, P0);
        g.step(TUNNEL);
        assert_eq!((g.count(Loc::Discard(P0), id::TUNNEL), golds(&g, P0)), (1, before));
        assert_ne!(g.asks().map(|a| a.2), Some(1));
    }

    /// Among several cards discarded together each asks for itself, once all are there, and before
    /// the card that discarded them goes on.
    #[test]
    fn each_of_several_discarded_together_is_asked() {
        for shown in 0..3 {
            let mut g = ready(&[id::CELLAR, id::TUNNEL, id::ESTATE, id::TUNNEL], &[id::SILVER; 3]);
            g.play(id::CELLAR);
            for c in [id::ESTATE, id::TUNNEL, id::TUNNEL] {
                g.step(card(c));
            }
            g.close(id::CELLAR);
            assert_eq!(g.size(Loc::Discard(P0)), 3);
            for i in 0..2 {
                assert_eq!(g.asks(), Some((P0, WINDOW, 1)), "{shown} {i}");
                assert_eq!(g.size(Loc::Hand(P0)), 0, "nothing drawn yet");
                g.step(if i < shown { TUNNEL } else { Choice::Stop });
            }
            assert_eq!((golds(&g, P0), g.size(Loc::Hand(P0))), (shown, 3));
        }
    }

    /// The other player's Attack makes P1 discard it: P1 is asked, in P0's turn.
    #[test]
    fn an_attack_makes_its_holder_show_it() {
        let mut g = ready(&[id::MILITIA], &[]);
        g.arrange(P1, &[id::TUNNEL, id::COPPER, id::COPPER, id::COPPER, id::ESTATE], &[id::COPPER; 5], &[], &[]);
        g.play(id::MILITIA);
        g.step(card(id::ESTATE));
        // The Tunnel is the one card left to pick.
        assert_eq!((g.asks(), offered(&g.legal())), (Some((P1, WINDOW, 1)), vec![None, Some("Tunnel")]));
        g.step(TUNNEL);
        assert_eq!((golds(&g, P1), golds(&g, P0)), (1, 0));
    }

    /// From the deck, and out of the cards set aside: Library's skipped cards are discarded at the
    /// end. A Tunnel shuffled back meanwhile is not there to be shown.
    #[test]
    fn from_the_deck_and_from_the_cards_set_aside() {
        let mut g = ready(&[], &[id::TUNNEL, id::COPPER]);
        g.run_steps(&[Step::DiscardFromDeck { player: P0, i: 0 }]);
        assert_eq!((g.asks().map(|a| a.2), offered(&g.legal())), (Some(1), vec![None, Some("Tunnel")]));
        g.step(TUNNEL);
        assert_eq!(golds(&g, P0), 1);

        let mut g = ready(&[], &[id::TUNNEL, id::COPPER, id::TUNNEL]);
        g.run_steps(&[Step::RevealTop { player: P0, n: 3 }, Step::DiscardAside { player: P0, only: None }]);
        for _ in 0..2 {
            assert_eq!(offered(&g.legal()), vec![None, Some("Tunnel")]);
            g.step(TUNNEL);
        }
        assert_eq!((golds(&g, P0), g.size(Loc::Aside(P0))), (2, 0));

        let mut g = ready(&[], &[id::TUNNEL]);
        g.run_steps(&[Step::DiscardFromDeck { player: P0, i: 0 }]);
        g.run_steps(&[Step::Draw { player: P0, left: 9, kind: crate::turn::Drawing::UpTo }]);
        assert_ne!(g.asks().map(|a| a.2), Some(1), "{:?}", g.asks());
    }

    /// Vassal waits for the card it discards while Tunnel asks: that card is in the other player's
    /// observation too.
    #[test]
    fn a_vassal_waits_over_the_window_for_a_card_both_see() {
        let mut g = ready(&[id::VASSAL], &[id::TUNNEL, id::COPPER]);
        g.play(id::VASSAL);
        assert_eq!(offered(&g.legal()), vec![None, Some("Tunnel")]);
        assert_eq!(g.s.observe(P1).unreached(), 0);
    }

    /// Its Gold is a gain, which a Watchtower answers.
    #[test]
    fn a_watchtower_takes_the_gold() {
        let mut g = ready(&[id::OASIS, id::TUNNEL, id::WATCHTOWER], &[id::COPPER]);
        g.play(id::OASIS);
        g.step(TUNNEL);
        g.step(TUNNEL);
        assert_eq!(offered(&g.legal()), vec![None, Some("Watchtower")]);
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(1));
        assert_eq!((g.count(Loc::Deck(P0), id::GOLD), golds(&g, P0)), (1, 0));
    }

    /// `docs/rules/cards/hinterlands.md`, Possession: the possessor chooses, and gains the Gold.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_the_gold() {
        let mut g = possessed(&["Tunnel", "Oasis"], &[id::OASIS, id::TUNNEL], &[id::COPPER]);
        g.play(id::OASIS);
        g.step(TUNNEL);
        assert_eq!((g.asks(), g.actor()), (Some((P1, WINDOW, 1)), Some(P0)));
        g.step(TUNNEL);
        assert_eq!((golds(&g, P0), golds(&g, P1)), (1, 0));
    }

    /// Of several cards discarded together the other player sees one, and that their owner is asked:
    /// not which other card asks, nor how many more wait. The question shown, that player knows it.
    #[test]
    fn the_other_player_sees_no_tunnel_until_it_is_shown() {
        let discarded = |third: CardId, seed| {
            let mut g = Game::with(&PILES, Rules::default(), seed);
            let hand = [id::CELLAR, id::COPPER, id::ESTATE, id::GOLD, id::TUNNEL, id::TUNNEL];
            g.arrange(P0, &hand, &[id::SILVER; 4], &[], &[]);
            g.action_phase();
            g.play(id::CELLAR);
            for c in [id::COPPER, third, id::TUNNEL] {
                g.step(card(c));
            }
            g.close(id::CELLAR);
            g
        };
        let mut tops = std::collections::BTreeSet::new();
        for (seed, third) in (0..12).flat_map(|seed| [(seed, id::TUNNEL), (seed, id::ESTATE)]) {
            let (mut a, b) = (discarded(third, seed), discarded(id::GOLD, seed));
            assert_eq!(a.asks(), Some((P0, WINDOW, 1)));
            let (top, other) = (a.top_of_discard(P0), b.top_of_discard(P0));
            let (oa, ob) = (a.s.observe(P1), b.s.observe(P1));
            assert_eq!(oa.unreached(), 0);
            for seed in 0..5 {
                let world = oa.determinize(&mut Rng::new(seed));
                assert!(world.observe(P1) == oa, "{seed}");
                assert!(world.count(Loc::Discard(P0), a.slot(id::TUNNEL)) > 0, "{seed}: a Tunnel asks");
            }
            if top == other {
                assert!(oa == ob, "{third:?} beside the Tunnel shows");
                tops.insert(top);
            }
            a.step(TUNNEL);
            assert!(a.seen(P1, Loc::Discard(P0), id::TUNNEL) > 0);
        }
        assert!(tops.len() > 1, "compared under a Copper and under a Tunnel: {tops:?}");
    }
}
