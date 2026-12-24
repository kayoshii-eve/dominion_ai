//! One coin (Dominion-Rules-DarkAges p.10).

use crate::card::prelude::*;

pub(crate) struct AbandonedMine;

impl Behavior for AbandonedMine {
    const ID: CardId = id::ABANDONED_MINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, AbandonedMine>, _me: Me) {
    h.plan().add_coins(1);
}

frames!(AbandonedMine => enum Frame {});

/// The pile of Ruins, which this card names.
#[cfg(test)]
mod tests {
    use crate::chance::Chance;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::state::State;
    use std::collections::BTreeMap;

    const M: CardId = id::ABANDONED_MINE;
    const RUINS: [CardId; 5] = [M, id::RUINED_LIBRARY, id::RUINED_MARKET, id::RUINED_VILLAGE, id::SURVIVORS];

    fn ready(piles: &[&str], lands: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::of(Kingdom::from_names(piles, lands).expect("a kingdom"), Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g
    }

    /// The known cards of the pile, from the top down, and how many lie face down.
    fn pile(g: &Game) -> (Vec<CardId>, u8) {
        let obs = g.s.observe(P1);
        (obs.pile(M), obs.face_down(M).0)
    }

    /// Dominion-Rules-DarkAges p.10: a coin, a card, a Buy, an Action.
    #[test]
    fn four_of_them_give_one_thing_each() {
        let of = |c: CardId| {
            let mut g = ready(&["Cultist", "Village"], &[], &[c, id::VILLAGE]);
            g.play(c);
            (g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0)))
        };
        assert_eq!(of(M), (0, 1, 1, 1));
        assert_eq!(of(id::RUINED_LIBRARY), (0, 1, 0, 2));
        assert_eq!(of(id::RUINED_MARKET), (0, 2, 0, 1));
        assert_eq!(of(id::RUINED_VILLAGE), (1, 1, 0, 1));
    }

    /// The same document p.3: ten cards with two players, the top one shown; the observation says
    /// how many lie under it and out of which, and names none of them as there.
    #[test]
    fn ten_cards_of_which_the_top_one_is_known() {
        let g = Game::new(&["Cultist"]);
        for obs in [P0, P1].map(|p| g.s.observe(p)) {
            let (known, (hidden, of)) = (obs.pile(M), obs.face_down(M));
            assert_eq!((known.len(), hidden, of.iter().map(|u| u.1).sum::<u8>()), (1, 9, 49));
            for c in RUINS {
                let top = u8::from(c == known[0]);
                assert_eq!(obs.known(crate::Zone::Supply, c), top, "{}", c.name());
                assert!(of.contains(&(c, 10 - top)));
            }
        }
    }

    /// Only the card on top is for sale, at no cost, and the next is turned up at once: a second Buy
    /// can take it.
    #[test]
    fn a_purchase_turns_up_the_next() {
        let mut g = ready(&["Cultist"], &[], &[]);
        g.show_on_pile(id::SURVIVORS);
        g.buy_phase(P0, &[]);
        g.set_buys(2);
        let sold = |g: &Game| RUINS.into_iter().filter(|&c| g.legal().contains(&card(c))).collect::<Vec<_>>();
        assert_eq!(sold(&g), [id::SURVIVORS]);
        g.step(card(id::SURVIVORS));
        let (known, hidden) = pile(&g);
        assert_eq!((known.len(), hidden, sold(&g)), (1, 8, known.clone()));
        g.step(card(known[0]));
        assert_eq!(pile(&g).1, 7);
    }

    /// A card put back lies face up on the one that was on top, which is known still and is on top
    /// again when the first is gone: nothing is drawn for it.
    #[test]
    fn a_card_put_back_covers_the_known_one() {
        let mut g = ready(&["Cultist"], &["Way of the Horse"], &[id::SURVIVORS, id::RUINED_VILLAGE]);
        g.show_on_pile(M);
        g.set_actions(3);
        let hidden = pile(&g).1;
        for c in [id::SURVIVORS, id::RUINED_VILLAGE] {
            g.play(c);
            g.step(card(id::WAY_OF_THE_HORSE));
        }
        assert_eq!(pile(&g), (vec![id::RUINED_VILLAGE, id::SURVIVORS, M], hidden));
        let obs = g.s.observe(P1);
        assert_eq!([M, id::SURVIVORS].map(|c| obs.known(crate::Zone::Supply, c)), [1, 1]);
        g.drain(id::RUINED_VILLAGE, 1);
        g.drain(id::SURVIVORS, 1);
        assert_eq!(pile(&g), (vec![M], hidden));
        g.drain(M, 1);
        assert_eq!((pile(&g).0.len(), pile(&g).1), (1, hidden - 1));
    }

    /// Put back onto the empty pile, a card is the whole pile, which is empty no more.
    #[test]
    fn a_card_put_back_onto_the_empty_pile() {
        let mut g = ready(&["Cultist"], &["Way of the Horse"], &[M]);
        while let Some(k) = g.s.top_ruins() {
            g.drain(g.s.id(k), 1);
        }
        assert_eq!((pile(&g), g.s.empty_supply_piles()), ((vec![], 0), 1));
        assert!(RUINS.iter().all(|&c| g.s.observe(P0).known(crate::Zone::Supply, c) == 0), "none is there");
        g.play(M);
        g.step(card(id::WAY_OF_THE_HORSE));
        assert_eq!((pile(&g), g.s.empty_supply_piles()), ((vec![M], 0), 0));
    }

    /// The next card is asked of `Chance` as the one above leaves, out of those nobody has seen: two
    /// chances turn up two cards from one state, whose observation could not tell them.
    #[test]
    fn what_lies_under_the_top_is_stored_nowhere() {
        let g = ready(&["Cultist"], &[], &[]);
        let top = pile(&g).0[0];
        let next = |seed: u64| {
            let mut g = g;
            g.rng = crate::selfcheck::Capped::test(seed);
            g.drain(top, 1);
            pile(&g).0[0]
        };
        let shown: std::collections::BTreeSet<CardId> = (0..60).map(next).collect();
        assert_eq!(shown.len(), 5, "every kind comes up");
    }

    /// A sampled state keeps what is known of the pile, and its own chance turns up the rest.
    #[test]
    fn a_sampled_state_draws_the_rest_anew() {
        let mut g = ready(&["Cultist"], &["Way of the Horse"], &[id::SURVIVORS]);
        g.play(id::SURVIVORS);
        g.step(card(id::WAY_OF_THE_HORSE));
        for viewer in [P0, P1] {
            let next = |seed: u64| {
                let mut sampled = g;
                sampled.s = g.s.observe(viewer).determinize(&mut crate::Rng::new(seed));
                assert_eq!(pile(&sampled), pile(&g));
                sampled.rng = crate::selfcheck::Capped::test(seed);
                pile(&g).0.iter().for_each(|&c| sampled.drain(c, 1));
                pile(&sampled).0[0]
            };
            let shown: std::collections::BTreeSet<CardId> = (0..60).map(next).collect();
            assert_eq!(shown.len(), 5);
        }
    }

    /// Answers the pile's draws by a list of ranks, one a draw, and the rest from a seed.
    struct Ranks<'a> {
        ranks: &'a [u16],
        at: usize,
        /// Of how many cards each draw was.
        of: Vec<u16>,
        rng: crate::Rng,
    }

    impl Chance for Ranks<'_> {
        fn card(&mut self, ev: &crate::DrawEvent<'_>) -> crate::DrawPick {
            if ev.kind() != crate::DrawKind::Pile {
                return self.rng.card(ev);
            }
            let r = self.ranks.get(self.at).copied().unwrap_or(0);
            self.at += 1;
            self.of.push(ev.total());
            ev.nth(r)
        }

        fn fate(&mut self, deck: crate::FateDeck, remaining: u16) -> u8 {
            self.rng.fate(deck, remaining)
        }
    }

    /// Fifty cards shuffled once and ten dealt, or each card drawn as it is turned up: every order of
    /// the first two cards is as likely. All 50 x 49 pairs of ranks are run through the engine and
    /// counted against the pairs of places in a shuffled fifty, ten of each kind.
    #[test]
    fn card_by_card_is_the_distribution_of_one_shuffle() {
        let kingdom = Kingdom::from_names(&["Cultist"], &[]).expect("a kingdom");
        let mut drawn: BTreeMap<[CardId; 2], u32> = BTreeMap::new();
        for first in 0..50 {
            let ranks = |second: u16| [first, second];
            for second in 0..49 {
                let ranks = ranks(second);
                let mut chance = Ranks { ranks: &ranks, at: 0, of: Vec::new(), rng: crate::Rng::new(1) };
                let mut s: State = kingdom.start(Rules::default(), &mut chance).expect("setup");
                let top = s.top_ruins().expect("a Ruins on top");
                let m = crate::zones::Move::Trash(top, Loc::Supply);
                s.zones.apply(&s.kinds, P0, P0, m, &mut chance);
                let next = s.top_ruins().expect("the next");
                assert_eq!(chance.of, [50, 49]);
                *drawn.entry([s.id(top), s.id(next)]).or_default() += 1;
            }
        }
        let mut shuffled: BTreeMap<[CardId; 2], u32> = BTreeMap::new();
        for (i, j) in (0..50).flat_map(|i| (0..50).map(move |j| (i, j))).filter(|(i, j)| i != j) {
            *shuffled.entry([RUINS[i / 10], RUINS[j / 10]]).or_default() += 1;
        }
        assert_eq!(drawn, shuffled);
    }

    /// Both players' logs say which card was turned up, after the gain that uncovered it, and the
    /// game replays from its record.
    #[test]
    fn the_log_says_what_is_turned_up_and_replays() {
        use crate::log::{replay, Event, GameLog, Recorder};
        let kingdom = Kingdom::from_names(&["Cultist"], &[]).expect("a kingdom");
        let (mut rng, mut events) = (crate::Rng::new(5), Vec::new());
        let rules = Rules::default();
        let mut s = kingdom.start(rules, &mut Recorder { inner: &mut rng, events: &mut events }).expect("setup");
        // Each turn buys the Ruins on top, until the pile is empty; then nothing, up to turn 40.
        while let Some(d) = s.decision().filter(|_| s.turn.number < 40) {
            let ruins = s.top_ruins().map(|k| card(s.id(k)));
            let legal = s.legal();
            let c = ruins.filter(|c| legal.contains(c)).unwrap_or(Choice::Stop);
            events.push(Event::Choice { actor: d.actor, choice: c });
            s.step(c, &mut Recorder { inner: &mut rng, events: &mut events }).expect("legal");
        }
        let turned = events.iter().filter(|e| matches!(e, Event::TurnedUp { .. })).count();
        assert_eq!(turned, 10, "each card once");
        let log = GameLog { kingdom, rules, fallback_seed: 0, events };
        assert!(matches!(replay(&log), Err(crate::Mismatch::Length { .. })), "it fits up to where it was cut");
    }

    /// The pile is one of the Action piles Obelisk can be on, and then every Ruins counts.
    #[test]
    fn obelisk_can_be_on_the_ruins() {
        let k = Kingdom::from_names(&["Cultist"], &["Obelisk"]).expect("a kingdom");
        let mut on_ruins = 0;
        for seed in 0..40 {
            let mut g = Game::of(k, Rules::default(), seed);
            let ruins = g.s.observe(P0).obelisk() == Some(M);
            on_ruins += u8::from(ruins);
            g.arrange(P0, &[id::SURVIVORS, id::RUINED_MARKET], &[], &[], &[]);
            assert_eq!(g.landmark_vp(), if ruins { [4, 0] } else { [0, 0] });
        }
        assert!((1..40).contains(&on_ruins), "{on_ruins}");
    }

    /// Band of Misfits plays the Ruins on top where it lies and no other; Populate takes one card of
    /// the pile.
    #[test]
    fn other_cards_have_the_top_one_alone() {
        let mut g = ready(&["Cultist", "Band of Misfits"], &[], &[id::BAND_OF_MISFITS]);
        g.show_on_pile(id::RUINED_MARKET);
        g.play(id::BAND_OF_MISFITS);
        let offers = |g: &Game| RUINS.into_iter().filter(|&c| g.legal().contains(&card(c))).collect::<Vec<_>>();
        assert_eq!(offers(&g), [id::RUINED_MARKET]);
        g.step(card(id::RUINED_MARKET));
        assert_eq!((g.buys(), pile(&g)), (2, (vec![id::RUINED_MARKET], 9)));

        let mut g = ready(&["Cultist"], &["Populate"], &[]);
        g.buy_phase(P0, &[id::GOLD; 5]);
        g.step(card(id::POPULATE));
        while g.s.decision().is_some_and(|d| d.kind.asker == Asker::Card(id::POPULATE)) {
            g.step(g.legal()[0]);
        }
        assert_eq!(pile(&g).1, 8, "one Ruins, though another came up");
        assert_eq!(g.count(Loc::Discard(P0), id::CULTIST), 1);
    }
}
