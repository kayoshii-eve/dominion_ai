//! Scenes of the Loot pile, of which nobody knows the top, beside the cards that read, gain, return
//! or play a Loot (docs/rules/cards/plunder.md, Loot).

use crate::card::{loot_pile, LOOT};
use crate::cards::Impl;
use crate::ids::Types;
use crate::selfcheck::kit::*;
use crate::setup::{Kingdom, SetupError};
use crate::turn::{GainTo, Step};
use crate::view::Entry;

const C: CardId = id::COPPER;

/// The known cards of the pile from the top down, how many lie face down, and out of which.
fn pile(g: &Game, viewer: Player) -> (Vec<CardId>, u8, Vec<(CardId, u8)>) {
    let obs = g.s.observe(viewer);
    let (n, of) = obs.face_down(id::AMPHORA);
    (obs.pile(id::AMPHORA), n, of)
}

fn loots() -> Vec<CardId> {
    let all = (0..crate::ids::CARD_COUNT as u16).map(CardId);
    all.filter(|&c| crate::ids::info(c).types.has(Types::LOOT)).collect()
}

fn gain(g: &Game, player: Player, to: GainTo) -> Step {
    Step::GainTop { player, pile: loot_pile(&g.s), to }
}

/// Every Loot a player has or has trashed.
fn out(g: &Game) -> Vec<(CardId, u8)> {
    let at = [P0, P1].into_iter().flat_map(|p| [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::InPlay(p)]);
    let at: Vec<Loc> = at.chain([Loc::Trash]).collect();
    let n = |c: CardId| at.iter().map(|&l| g.count(l, c)).sum::<u8>();
    loots().into_iter().map(|c| (c, n(c))).filter(|&(_, n)| n > 0).collect()
}

/// DomPlunder p.2, p.3: two of each of fifteen, face down, beside the Supply. Both players know what is
/// in the pile and nothing of its order.
#[test]
fn thirty_cards_of_which_none_is_known() {
    let mut g = Game::loots(&["Workshop"], &[]);
    assert_eq!(loots().len(), 15);
    for p in [P0, P1] {
        let (known, hidden, of) = pile(&g, p);
        assert_eq!((known.len(), hidden, of), (0, 30, loots().into_iter().map(|c| (c, 2)).collect()));
    }
    g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
    assert!(loots().into_iter().all(|c| !g.legal().contains(&card(c)) && !g.s.in_supply(g.slot(c))));
}

/// The pile comes with a card that gains a Loot and with no other. Until every Loot runs, only
/// `Kingdom::on_trial` takes such a card.
#[test]
fn the_pile_comes_with_a_card_that_gains_one() {
    assert_eq!(Game::new(&["Village"]).s.slot_of(id::AMPHORA), None);
    let egg = Kingdom::from_names(&["Jewelled Egg"], &[]);
    let missing = &[id::JEWELS, id::PUZZLE_BOX];
    assert_eq!(egg, Err(SetupError::LootsMissing { card: id::JEWELLED_EGG, missing }));
    let looting = Kingdom::from_names(&["Village"], &["Looting"]);
    assert_eq!(looting, Err(SetupError::LootsMissing { card: id::LOOTING, missing }));
    for c in [id::JEWELLED_EGG, id::LOOTING] {
        assert_eq!(Impl::of(c).expect("a card file").companions(), LOOT);
    }
    let both = Kingdom::on_trial(&["Jewelled Egg"], &["Looting"]).expect("runs");
    let g = Game::of(both, Rules::default(), 17);
    assert_eq!(pile(&g, P0).1, 30, "one pile for the two");
}

/// A gain draws the card out of all that lie there, both see it, and the next one is unknown again.
/// Where the card goes changes nothing of that.
#[test]
fn a_gain_shows_its_card_and_no_other() {
    for to in [GainTo::Discard, GainTo::Hand, GainTo::DeckTop] {
        let mut g = Game::loots(&[], &[]);
        let st = gain(&g, P0, to);
        let logs = [P0, P1].map(|p| g.log_of(st, p));
        assert_eq!(logs[0], logs[1], "both read the same");
        assert!(!logs[0].iter().any(|e| matches!(e, Entry::TurnedUp { .. })), "the gain names it: {:?}", logs[0]);
        let before = pile(&g, P1);
        g.run_steps(&[st]);
        let got = out(&g);
        assert_eq!(got.len(), 1);
        let (loot, _) = got[0];
        let (known, hidden, of) = pile(&g, P1);
        assert_eq!((known.len(), hidden), (0, 29));
        let less = before.2.iter().map(|&(c, n)| (c, n - u8::from(c == loot)));
        assert_eq!(of, less.collect::<Vec<_>>());
    }
}

/// Every card of the pile comes out once, whatever `Chance` says, and an empty pile gives nothing. It
/// is no pile of the Supply: it ends no game and counts as no empty pile.
#[test]
fn the_pile_runs_out() {
    let mut g = Game::loots(&["City"], &[]);
    for left in (0..30).rev() {
        g.run_steps(&[gain(&g, P0, GainTo::Hand)]);
        assert_eq!(pile(&g, P1).1, left);
    }
    assert_eq!(out(&g), loots().into_iter().map(|c| (c, 2)).collect::<Vec<_>>());
    let before = g.size(Loc::Hand(P0));
    g.run_steps(&[gain(&g, P0, GainTo::Hand)]);
    assert_eq!((g.size(Loc::Hand(P0)), g.s.zones.empty_supply_piles()), (before, 0));
    assert!(g.s.decision().is_some(), "the game goes on");
}

/// A Spell Scroll sent back by a Way lies on top, known to both, and is the next one gained; the one
/// under it is unknown as before.
#[test]
fn a_loot_put_back_is_known_and_comes_first() {
    for way in [id::WAY_OF_THE_HORSE, id::WAY_OF_THE_BUTTERFLY] {
        let mut g = Game::loots(&["Village"], &[way.name()]);
        g.arrange(P0, &[id::SPELL_SCROLL], &[C; 8], &[], &[]);
        assert_eq!(pile(&g, P1).1, 29);
        g.action_phase();
        g.play(id::SPELL_SCROLL);
        g.step(card(way));
        if way == id::WAY_OF_THE_BUTTERFLY {
            g.step(Choice::Mode(0));
        }
        for p in [P0, P1] {
            let (known, hidden, of) = pile(&g, p);
            assert_eq!((known, hidden), (vec![id::SPELL_SCROLL], 29), "{}", way.name());
            assert!(of.contains(&(id::SPELL_SCROLL, 1)));
        }
        let mut twice = g;
        twice.run_steps(&[gain(&g, P1, GainTo::Discard), gain(&g, P1, GainTo::Discard)]);
        assert_eq!(pile(&twice, P0).1, 28);
        g.run_steps(&[gain(&g, P1, GainTo::Discard)]);
        assert_eq!((g.count(Loc::Discard(P1), id::SPELL_SCROLL), pile(&g, P0).0.len(), pile(&g, P0).1), (1, 0, 29));
    }
}

/// What the possessed player would gain, the possessor gains, whichever card it is.
#[test]
fn in_a_possessed_turn_the_possessor_gains_it() {
    let mut g = possessed(&["Jewelled Egg", "Chapel"], &[id::CHAPEL, id::JEWELLED_EGG], &[C; 6]);
    g.play(id::CHAPEL);
    g.step(card(id::JEWELLED_EGG));
    g.close(id::CHAPEL);
    let loot = out(&g);
    assert_eq!(loot.len(), 1);
    assert_eq!(g.count(Loc::Discard(P0), loot[0].0), 1);
}

/// Two worlds that differ only in the order of the pile are one state: nothing holds an order. A
/// sampled world keeps what is known and draws the next card by its own chance.
#[test]
fn a_sampled_world_draws_the_next_loot_anew() {
    let mut g = Game::loots(&[], &[]);
    g.run_steps(&[gain(&g, P0, GainTo::Hand)]);
    for viewer in [P0, P1] {
        let mut next = std::collections::BTreeSet::new();
        for seed in 0..60 {
            let mut sampled = g;
            sampled.s = g.s.observe(viewer).determinize(&mut crate::Rng::new(seed));
            assert_eq!(pile(&sampled, viewer), pile(&g, viewer));
            sampled.rng = crate::selfcheck::Capped::test(seed);
            sampled.run_steps(&[gain(&g, P1, GainTo::DeckTop)]);
            next.extend(out(&sampled).into_iter().filter(|&(c, _)| sampled.count(Loc::Deck(P1), c) > 0));
        }
        assert!(next.len() > 10, "the next card can be nearly any: {next:?}");
    }
}

/// The draw is one card out of those left, each copy as likely as another: `Chance` is asked once, with
/// the whole rest.
#[test]
fn chance_is_asked_once_with_all_that_is_left() {
    struct Asked(crate::Rng, Vec<(crate::DrawKind, u16)>);
    impl crate::Chance for Asked {
        fn card(&mut self, ev: &crate::DrawEvent<'_>) -> crate::DrawPick {
            self.1.push((ev.kind(), ev.total()));
            self.0.card(ev)
        }

        fn fate(&mut self, deck: crate::FateDeck, remaining: u16) -> u8 {
            self.0.fate(deck, remaining)
        }
    }
    let mut g = Game::loots(&[], &[]);
    let mut chance = Asked(crate::Rng::new(3), Vec::new());
    let pile = loot_pile(&g.s);
    for _ in 0..3 {
        let s = &mut g.s;
        let k = s.zones.turn_up_top(&s.kinds, pile, &mut chance).expect("a card");
        assert_eq!(s.zones.turn_up_top(&s.kinds, pile, &mut chance), Some(k), "known now");
        s.zones.apply(&s.kinds, P0, P0, crate::zones::Move::Gain(k, GainTo::Discard), &mut chance);
    }
    let asked: Vec<u16> = chance.1.iter().filter(|a| a.0 == crate::DrawKind::Pile).map(|a| a.1).collect();
    assert_eq!(asked, [30, 29, 28]);
}

/// A game with Loots replays from its record, each gain with its card.
#[test]
fn a_game_with_loots_replays() {
    use crate::log::{replay, Event, GameLog, Recorder};
    let kingdom = Kingdom::on_trial(&["Village"], &["Looting"]).expect("a kingdom");
    let (mut rng, mut events) = (crate::Rng::new(5), Vec::new());
    let rules = Rules::default();
    let mut s = kingdom.start(rules, &mut Recorder { inner: &mut rng, events: &mut events }).expect("setup");
    let mut bought = 0;
    for _ in 0..900 {
        let Some(d) = s.decision() else { break };
        let legal = s.legal().as_slice().to_vec();
        let want = [Choice::Mode(0), card(id::LOOTING), card(id::GOLD), card(id::SILVER), Choice::Stop];
        let c = want.into_iter().find(|c| legal.contains(c)).unwrap_or(legal[0]);
        bought += usize::from(c == card(id::LOOTING));
        events.push(Event::Choice { actor: d.actor, choice: c });
        s.step(c, &mut Recorder { inner: &mut rng, events: &mut events }).expect("legal");
    }
    let turned = events.iter().filter(|e| matches!(e, Event::TurnedUp { .. })).count();
    assert!(turned == bought.min(30) && bought > 3, "{turned} of {bought}");
    let log = GameLog { kingdom, rules, fallback_seed: 0, events };
    match replay(&log) {
        Ok(_) | Err(crate::Mismatch::Length { .. }) => {}
        Err(e) => panic!("{e:?}"),
    }
}

/// The encoding has no field for a pile whose top is unknown: the card that brings it is refused.
#[test]
fn the_encoding_refuses_the_cards_that_bring_the_pile() {
    let egg = Game::loots(&[], &[]);
    let looting = Kingdom::on_trial(&["Village"], &["Looting"]).expect("runs");
    let looting = Game::of(looting, Rules::default(), 17);
    for (g, c) in [(egg, id::JEWELLED_EGG), (looting, id::LOOTING)] {
        match crate::encode::check_setup(&g.s.observe(P0)) {
            Err(SetupError::NotEncoded { card, .. }) => assert_eq!(card, c),
            other => panic!("{other:?}"),
        }
    }
}

/// Spell Scroll plays the card it gained from the discard pile.
#[test]
fn every_action_and_treasure_is_gained_to_the_discard_pile() {
    for c in (0..crate::ids::CARD_COUNT as u16).map(CardId) {
        let t = crate::ids::info(c).types;
        if let Some(imp) = Impl::of(c).filter(|_| t.has(Types::ACTION) || t.has(Types::TREASURE)) {
            assert_eq!(imp.gained_to(), GainTo::Discard, "{}", c.name());
        }
    }
}

/// What acts on a gain reads the card that came out: Collection counts a Spell Scroll, an Action, and
/// no other Loot; Watchtower takes the card from where it went.
#[test]
fn what_hears_a_gain_reads_the_card_and_not_the_pile() {
    let mut g = Game::loots(&["Collection", "Watchtower"], &[]);
    g.arrange(P0, &[id::COLLECTION, id::WATCHTOWER], &[C; 5], &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.play(id::COLLECTION);
    for (loot, tokens) in [(id::SWORD, 0), (id::SPELL_SCROLL, 1)] {
        g.show_on_pile(loot);
        g.run_steps(&[gain(&g, P0, GainTo::Hand)]);
        while !g.legal().contains(&card(id::WATCHTOWER)) {
            let c = g.legal()[0];
            g.step(c);
        }
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        while !matches!(g.asks(), Some((P0, Asker::Turn(_), _))) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!((g.vp_tokens(), g.count(Loc::Trash, loot)), ([tokens, 0], 1), "{}", loot.name());
    }
}
