//! Scenes of the cards of `coffers.rs`, written from `docs/rules/` alone.

use super::kit::*;
use crate::state::Tokens;
use std::collections::BTreeSet;

const DECK: [CardId; 12] = [id::COPPER; 12];

/// `Game::step` with a card, which says where it was not offered.
trait Pick {
    fn pick(&mut self, c: CardId);
}

impl Pick for Game {
    #[track_caller]
    fn pick(&mut self, c: CardId) {
        let legal = self.legal();
        assert!(legal.contains(&card(c)), "{} is not among {legal:?}, asked by {:?}", c.name(), self.asks());
        self.step(card(c));
    }
}

fn game(piles: &[&str], lands: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
    let mut g = Game::traits(piles, lands, &[]);
    g.arrange(P0, hand, top, &[], &[]);
    g.action_phase();
    g.set_actions(9);
    g
}

/// Coffers and Villagers of `p`.
fn mats(g: &Game, p: Player) -> (u16, u16) {
    let t = g.tokens(p);
    (t.0, t.1)
}

/// Answers `c` where the card `by` asks and offers it; the run loop has taken an only answer.
fn answer(g: &mut Game, by: CardId, c: CardId) {
    if g.asks().is_some_and(|a| a.1 == Asker::Card(by)) && g.legal().contains(&card(c)) {
        g.pick(c);
    }
}

/// The cards offered, sorted by name, and whether Stop is.
fn choices(g: &Game) -> (Vec<&'static str>, bool) {
    let legal = g.legal();
    let mut names: Vec<_> = offered(&legal).into_iter().flatten().collect();
    names.sort_unstable();
    (names, legal.contains(&Choice::Stop))
}

fn asker(g: &Game) -> Option<Asker> {
    g.asks().map(|a| a.1)
}

fn asks_card(g: &Game, c: CardId) -> bool {
    asker(g) == Some(Asker::Card(c))
}

/// Plays Chapel from hand and trashes `cards` with it.
fn chapel(g: &mut Game, cards: &[CardId]) {
    g.pick(id::CHAPEL);
    let mut cards = cards.to_vec();
    cards.sort_by_key(|&c| g.slot(c));
    for c in cards {
        g.pick(c);
    }
    g.close(id::CHAPEL);
}

// Candlestick Maker

#[test]
fn candlestick_maker_however_it_is_played() {
    for &host in Host::of(id::CANDLESTICK_MAKER) {
        let mut g = hosted(host, id::CANDLESTICK_MAKER, &[], &[]);
        host.again(&mut g);
        let n = host.plays();
        assert_eq!((g.actions() as u16, g.buys() as u16, mats(&g, P0)), (n, 1 + n, (n, 0)), "{host:?}");
        assert_eq!((g.coins(), mats(&g, P1)), (0, (0, 0)), "{host:?}");
    }
    for (by, g) in commanded(id::CANDLESTICK_MAKER, &[], &DECK) {
        assert_eq!((g.actions(), g.buys(), mats(&g, P0)), (1, 2, (1, 0)), "{}", by.name());
    }
}

// Plaza

#[test]
fn plaza_with_no_treasure_no_deck_or_the_minus_card_token() {
    let mut g = game(&["Plaza"], &[], &[id::PLAZA, id::ESTATE], &[id::ESTATE, id::GOLD]);
    g.pick(id::PLAZA);
    assert_eq!((asks_card(&g, id::PLAZA), mats(&g, P0), g.actions()), (false, (0, 0), 10));

    let mut g = game(&["Plaza"], &[], &[id::PLAZA], &[]);
    g.pick(id::PLAZA);
    assert_eq!((asks_card(&g, id::PLAZA), mats(&g, P0), g.actions()), (false, (0, 0), 10));

    let mut g = game(&["Plaza", "Relic"], &[], &[id::PLAZA, id::ESTATE], &[id::GOLD]);
    g.set_tokens(P0, 0, 0, Tokens::MINUS_CARD);
    g.pick(id::PLAZA);
    assert_eq!((asks_card(&g, id::PLAZA), g.size(Loc::Hand(P0)), g.tokens(P0)), (false, 1, (0, 0, 0)));

    // The draw shuffles the discard pile in.
    let mut g = Game::new(&["Plaza"]);
    g.arrange(P0, &[id::PLAZA], &[], &[], &[id::SILVER]);
    g.action_phase();
    g.pick(id::PLAZA);
    assert_eq!(choices(&g), (vec!["Silver"], true));
}

#[test]
fn plaza_twice_and_not_in_play() {
    for &host in Host::of(id::PLAZA) {
        let mut g = hosted(host, id::PLAZA, &[id::SILVER, id::GOLD], &[id::ESTATE, id::ESTATE]);
        g.pick(id::SILVER);
        host.again(&mut g);
        if host.plays() == 2 {
            g.pick(id::GOLD);
        }
        let n = host.plays();
        assert_eq!((mats(&g, P0), g.actions() as u16), ((n, 0), 2 * n), "{host:?}");
    }
}

/// A Treasure that is a Victory card too is one; a Treasure of the kingdom is one.
#[test]
fn plaza_takes_a_card_of_two_types() {
    let mut g = game(&["Plaza", "Harem", "Ducat"], &[], &[id::PLAZA, id::HAREM, id::DUCAT], &[id::ESTATE]);
    g.pick(id::PLAZA);
    assert_eq!(choices(&g).0.len(), 2);
    g.pick(id::HAREM);
    assert_eq!(mats(&g, P0), (1, 0));
}

#[test]
fn plaza_in_a_possessed_turn() {
    let mut g = possessed(&["Plaza"], &[id::PLAZA, id::GOLD], &DECK);
    g.pick(id::PLAZA);
    assert_eq!((g.actor(), asker(&g)), (Some(P0), Some(Asker::Card(id::PLAZA))));
    g.pick(id::GOLD);
    assert_eq!((mats(&g, P0), mats(&g, P1), g.count(Loc::Discard(P1), id::GOLD)), ((0, 0), (1, 0), 1));
}

/// The other player learns the discarded card and nothing of the drawn one or of the hand.
#[test]
fn plaza_shows_the_discard_alone() {
    let w = worlds(&["Plaza"], id::GOLD, id::ESTATE, |g, x, y| {
        g.arrange(P0, &[id::PLAZA, id::SILVER, id::COPPER, y], &[&[x], &DECK[..]].concat(), &[], &[]);
        g.action_phase();
    });
    unseen(P1, w, &[card(id::PLAZA), card(id::SILVER)]);
    let w = worlds(&["Plaza"], id::GOLD, id::ESTATE, |g, x, y| {
        g.arrange(P0, &[id::PLAZA, id::SILVER, id::COPPER, x], &[&DECK[..], &[y]].concat(), &[], &[]);
        g.action_phase();
    });
    unseen(P1, w, &[card(id::PLAZA), Choice::Stop]);
}

// Butcher

/// Every end of the Butcher in progress: the cards gained by `p`, its owner's Coffers, the coins.
fn butcher_ends(g: &Game, gainer: Player, owner: Player) -> BTreeSet<(Vec<&'static str>, u16, u16)> {
    let kinds = |g: &Game| -> Vec<(&'static str, u8)> {
        g.s.kinds.slots().map(|k| (g.s.kinds.id_of(k).name(), g.s.count(Loc::Discard(gainer), k))).collect()
    };
    let start = kinds(g);
    g.every_end(Asker::Card(id::BUTCHER))
        .iter()
        .map(|e| {
            let got = kinds(e);
            let new = start.iter().zip(&got).flat_map(|(a, b)| vec![a.0; (b.1 - a.1) as usize]).collect();
            (new, mats(e, owner).0, e.coins())
        })
        .collect()
}

/// What the rules allow with `c` Coffers after a card of cost (coins, Potion, Debt) was trashed:
/// any number removed for the limit, any number spent for coins, and a gain where one is allowed.
fn butcher_rule(g: &Game, c: u16, cost: (u16, u8, u8)) -> BTreeSet<(Vec<&'static str>, u16, u16)> {
    let mut all = BTreeSet::new();
    for spent in 0..=c {
        for n in 0..=c - spent {
            let mut any = false;
            for k in g.s.kinds.slots() {
                if !g.s.in_supply(k) || g.s.count(Loc::Supply, k) == 0 {
                    continue;
                }
                let of = g.s.cost_of(k);
                if u16::from(of.coins) <= cost.0 + n && of.potion as u8 <= cost.1 && of.debt <= cost.2 {
                    any = true;
                    all.insert((vec![g.s.kinds.id_of(k).name()], c - spent - n, g.coins() + spent));
                }
            }
            if !any {
                all.insert((vec![], c - spent - n, g.coins() + spent));
            }
        }
    }
    all
}

#[test]
fn butcher_gains_up_to_the_cost_and_the_tokens_removed() {
    let piles = ["Butcher", "Familiar", "Transmute", "Overlord", "City Quarter", "Village", "Smithy", "Laboratory"];
    for (trashed, cost, had) in [
        (id::ESTATE, (2, 0, 0), 0),
        (id::COPPER, (0, 0, 0), 3),
        (id::GOLD, (6, 0, 0), 0),
        (id::FAMILIAR, (3, 1, 0), 1),
        (id::TRANSMUTE, (0, 1, 0), 2),
        (id::OVERLORD, (0, 0, 8), 0),
    ] {
        let mut g = game(&piles, &[], &[id::BUTCHER, trashed, id::ESTATE], &[]);
        g.set_tokens(P0, had, 0, 0);
        g.pick(id::BUTCHER);
        assert_eq!(mats(&g, P0), (had + 2, 0), "before the trash");
        g.pick(trashed);
        assert_eq!(g.size(Loc::Hand(P0)), 1);
        assert_eq!(butcher_ends(&g, P0, P0), butcher_rule(&g, had + 2, cost), "{}", trashed.name());
    }
}

/// Many tokens: the limit reaches a Province from a Copper, and none is lost by the count.
#[test]
fn butcher_with_many_tokens() {
    let mut g = game(&["Butcher"], &[], &[id::BUTCHER, id::COPPER], &[]);
    g.set_tokens(P0, 9, 0, 0);
    g.pick(id::BUTCHER);
    g.pick(id::COPPER);
    assert_eq!(butcher_ends(&g, P0, P0), butcher_rule(&g, 11, (0, 0, 0)));
}

/// The costs are those of now: a Highway in play lowers the trashed card and the piles alike.
#[test]
fn butcher_reads_the_costs_of_now() {
    let hand = [id::HIGHWAY, id::BUTCHER, id::SMITHY, id::ESTATE];
    let mut g = game(&["Butcher", "Highway", "Smithy", "Village"], &[], &hand, &DECK);
    g.pick(id::HIGHWAY);
    g.pick(id::BUTCHER);
    g.pick(id::SMITHY);
    assert_eq!(butcher_ends(&g, P0, P0), butcher_rule(&g, 2, (3, 0, 0)));

    let mut g = Game::traits(&["Butcher", "Smithy", "Village"], &["Cheap"], &[("Cheap", "Smithy")]);
    g.arrange(P0, &[id::BUTCHER, id::SMITHY], &DECK, &[], &[]);
    g.action_phase();
    g.pick(id::BUTCHER);
    g.pick(id::SMITHY);
    assert_eq!(butcher_ends(&g, P0, P0), butcher_rule(&g, 2, (3, 0, 0)));
}

/// The number is chosen after the trash and all it does: the token of a trashed Silk Merchant can
/// be removed for the gain.
#[test]
fn butcher_can_remove_the_token_the_trash_gave() {
    let mut g = game(&["Butcher", "Silk Merchant"], &[], &[id::BUTCHER, id::SILK_MERCHANT], &DECK);
    g.pick(id::BUTCHER);
    g.pick(id::SILK_MERCHANT);
    while !asks_card(&g, id::BUTCHER) {
        g.step(g.legal()[0]);
    }
    assert_eq!(mats(&g, P0), (3, 1));
    let ends = butcher_ends(&g, P0, P0);
    assert!(ends.contains(&(vec!["Gold"], 1, 0)), "{ends:?}");
    assert!(ends.iter().all(|e| e.0 != ["Province"]));
}

/// With no pile that cheap the card is trashed and nothing gained.
#[test]
fn butcher_with_nothing_cheap_enough() {
    let mut g = game(&["Butcher"], &[], &[id::BUTCHER, id::COPPER, id::BUTCHER], &DECK);
    for c in [id::COPPER, id::CURSE] {
        let n = g.count(Loc::Supply, c);
        g.drain(c, n);
    }
    g.pick(id::BUTCHER);
    g.pick(id::COPPER);
    assert_eq!(butcher_ends(&g, P0, P0), butcher_rule(&g, 2, (0, 0, 0)));
}

#[test]
fn butcher_twice_and_not_in_play() {
    for &host in Host::of(id::BUTCHER) {
        let mut g = hosted(host, id::BUTCHER, &[id::GOLD, id::GOLD], &[]);
        for i in 0..host.plays() {
            if i == 1 {
                host.again(&mut g);
            }
            assert_eq!(mats(&g, P0).0, 2 * (i + 1), "{host:?}");
            g.pick(id::GOLD);
            let golds = |g: &Game| u16::from(g.count(Loc::Discard(P0), id::GOLD));
            // Under Throne Room the second play has begun when the first has gained.
            let had = if host == Host::Throne { 4 } else { 2 * (i + 1) };
            let (mut open, mut done) = (vec![g], None);
            while let Some(g) = open.pop() {
                if golds(&g) == i + 1 {
                    done = done.or((mats(&g, P0).0 == had && g.size(Loc::Discard(P0)) == i + 1).then_some(g));
                } else if asks_card(&g, id::BUTCHER) {
                    open.extend(g.legal().into_iter().map(|c| {
                        let mut next = g;
                        next.step(c);
                        next
                    }));
                }
            }
            g = done.expect("a Gold for a Gold and no token");
        }
    }
}

#[test]
fn butcher_shows_the_trash_and_the_gain_alone() {
    let w = worlds(&["Butcher"], id::GOLD, id::SILVER, |g, x, y| {
        g.arrange(P0, &[id::BUTCHER, id::ESTATE, id::COPPER, x], &[&DECK[..], &[y]].concat(), &[], &[]);
        g.action_phase();
    });
    unseen(P1, w, &[card(id::BUTCHER), card(id::ESTATE)]);
    let w = worlds(&["Butcher"], id::GOLD, id::SILVER, |g, x, y| {
        g.arrange(P0, &[id::BUTCHER, id::ESTATE, id::COPPER, x], &[&DECK[..], &[y]].concat(), &[], &[]);
        g.action_phase();
    });
    unseen(P1, w, &[card(id::BUTCHER), Choice::Stop]);
}

// Lackeys, Silk Merchant and Spices

#[test]
fn lackeys_and_silk_merchant_draw_two_and_give_no_token_when_played() {
    for (c, buys) in [(id::LACKEYS, 0), (id::SILK_MERCHANT, 1)] {
        for &host in Host::of(c) {
            let mut g = hosted(host, c, &[], &[]);
            host.again(&mut g);
            let n = host.plays();
            assert_eq!((g.size(Loc::Hand(P0)), mats(&g, P0)), (2 * n, (0, 0)), "{} {host:?}", c.name());
            assert_eq!(g.buys() as u16, 1 + buys * n, "{} {host:?}", c.name());
        }
        for (by, g) in commanded(c, &[], &DECK) {
            assert_eq!((g.size(Loc::Hand(P0)), mats(&g, P0)), (2, (0, 0)), "{}", by.name());
        }
        let mut g = Game::new(&[c.name(), "Relic"]);
        g.arrange(P0, &[c], &[id::GOLD], &[], &[id::SILVER]);
        g.action_phase();
        g.set_tokens(P0, 0, 0, Tokens::MINUS_CARD);
        g.pick(c);
        assert_eq!((g.size(Loc::Hand(P0)), g.tokens(P0)), (1, (0, 0, 0)));
        alike(P1, drawing(&[c.name()], c, 2), 1, playing(&[id::LACKEYS, id::SILK_MERCHANT]));
        unseen(P1, holding(&[c.name()], c, 2), &[card(c)]);
    }
}

#[test]
fn a_gain_gives_its_gainer_the_tokens_on_any_turn() {
    for (c, want) in [(id::LACKEYS, (0, 2)), (id::SILK_MERCHANT, (1, 1)), (id::SPICES, (2, 0))] {
        for p in [P0, P1] {
            for to in 0..2 {
                let mut g = game(&[c.name(), "Watchtower"], &[], &[], &DECK);
                let mut rng = g.rng;
                for _ in 0..to + 1 {
                    g.gain_in_turn(c, &[p], &mut rng);
                    g = windows(&g)[0];
                }
                assert_eq!((g.turn().0, mats(&g, p.other())), (P0, (0, 0)));
                assert_eq!(mats(&g, p), (want.0 * (to + 1), want.1 * (to + 1)), "{} {p:?}", c.name());
            }
        }
        // Bought in a possessed turn it is the possessor's gain.
        let mut g = possessed(&[c.name()], &[], &DECK);
        g.buy_phase(P1, &[id::GOLD, id::GOLD]);
        g.pick(c);
        g = windows(&g)[0];
        assert_eq!((mats(&g, P0), mats(&g, P1)), (want, (0, 0)), "{}", c.name());
    }
}

/// Bought, its Coffers pay for the next purchase of the same turn.
#[test]
fn spices_bought_pay_for_the_next_purchase() {
    let mut g = Game::new(&["Spices"]);
    g.buy_phase(P0, &[id::SPICES, id::GOLD]);
    assert_eq!((g.coins(), g.buys(), mats(&g, P0)), (5, 2, (0, 0)));
    g.pick(id::SPICES);
    assert_eq!((g.coins(), g.buys(), mats(&g, P0)), (0, 1, (2, 0)));
    g.step(Choice::SPEND_COFFERS);
    g.step(Choice::SPEND_COFFERS);
    g.pick(id::ESTATE);
    assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), mats(&g, P0)), (1, (0, 0)));
}

#[test]
fn a_silver_s_token_takes_a_coin_of_spices() {
    let mut g = Game::new(&["Spices", "Relic"]);
    g.arrange(P0, &[id::SPICES], &DECK, &[], &[]);
    g.action_phase();
    g.set_tokens(P0, 0, 0, Tokens::MINUS_COIN);
    g.until(P0, Phase::Treasure);
    g.pick(id::SPICES);
    assert_eq!((g.coins(), g.buys(), g.tokens(P0)), (1, 2, (0, 0, 0)));
}

/// A Watchtower that trashes the gained Silk Merchant has it give twice; Lackeys and Spices give
/// for the gain alone, moved or not.
#[test]
fn a_watchtower_moves_the_gained_card() {
    for (c, want) in [(id::LACKEYS, (0, 2)), (id::SILK_MERCHANT, (2, 2)), (id::SPICES, (2, 0))] {
        let mut g = Game::new(&[c.name(), "Watchtower"]);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.set_buys(3);
        g.to_hand(P0, id::WATCHTOWER);
        g.pick(c);
        let ends = windows(&g);
        assert!(ends.iter().any(|e| e.count(Loc::Trash, c) > 0), "{}", c.name());
        for e in &ends {
            let trashed = e.count(Loc::Trash, c) > 0;
            let once = match c {
                id::SILK_MERCHANT => (1, 1),
                _ => want,
            };
            assert_eq!(mats(e, P0), if trashed { want } else { once }, "{}", c.name());
        }
    }
}

/// Every state in which the turn asks again, over every answer that spends no token.
fn windows(g: &Game) -> Vec<Game> {
    let (mut ends, mut open) = (vec![], vec![(*g, 0)]);
    while let Some((g, n)) = open.pop() {
        let at_turn = matches!(g.asks(), Some((_, Asker::Turn(_), 0)) | None);
        if at_turn {
            ends.push(g);
            continue;
        }
        assert!(n < 12, "still {:?}", g.asks());
        for c in g.legal() {
            if c != Choice::SPEND_COFFERS && c != Choice::PAY_DEBT {
                let mut next = g;
                next.step(c);
                open.push((next, n + 1));
            }
        }
    }
    ends
}

/// The one who trashes it gets the tokens: the player of the turn, the other player asked by a
/// Bishop, the owner of a deck an Attack trashes from, the possessed player.
#[test]
fn a_trashed_silk_merchant_pays_its_trasher() {
    let mut g = game(&["Silk Merchant", "Chapel"], &[], &[id::CHAPEL, id::SILK_MERCHANT, id::SILK_MERCHANT], &DECK);
    chapel(&mut g, &[id::SILK_MERCHANT, id::SILK_MERCHANT]);
    let ends = windows(&g);
    assert!(ends.iter().all(|e| (mats(e, P0), mats(e, P1)) == ((2, 2), (0, 0))), "both of one Chapel");

    let mut g = game(&["Silk Merchant", "Bishop"], &[], &[id::BISHOP, id::ESTATE], &DECK);
    g.arrange(P1, &[id::SILK_MERCHANT, id::COPPER], &DECK, &[], &[]);
    g.pick(id::BISHOP);
    answer(&mut g, id::BISHOP, id::ESTATE);
    g.pick(id::SILK_MERCHANT);
    assert!(windows(&g).iter().all(|e| (mats(e, P0), mats(e, P1)) == ((0, 0), (1, 1))));

    let mut g = game(&["Silk Merchant", "Swindler", "Smithy"], &[], &[id::SWINDLER], &DECK);
    g.arrange(P1, &[], &[id::SILK_MERCHANT, id::COPPER], &[], &[]);
    g.pick(id::SWINDLER);
    let tokens: BTreeSet<_> = windows(&g).iter().map(|e| (mats(e, P0), mats(e, P1))).collect();
    assert_eq!(tokens, BTreeSet::from([((0, 0), (1, 1)), ((0, 0), (2, 2))]), "another one for it, or not");

    let mut g = possessed(&["Silk Merchant", "Chapel"], &[id::CHAPEL, id::SILK_MERCHANT], &DECK);
    chapel(&mut g, &[id::SILK_MERCHANT]);
    assert!(windows(&g).iter().all(|e| (mats(e, P0), mats(e, P1)) == ((0, 0), (1, 1))));
}

/// An Estate with it under the token is no Silk Merchant when trashed or gained.
#[test]
fn an_inherited_silk_merchant_pays_nothing() {
    let mut g = game(&["Silk Merchant", "Chapel"], &["Inheritance"], &[id::CHAPEL, id::ESTATE], &DECK);
    g.set_heir(P0, id::SILK_MERCHANT);
    chapel(&mut g, &[id::ESTATE]);
    let mut rng = g.rng;
    g.gain_in_turn(id::ESTATE, &[P0], &mut rng);
    assert_eq!(mats(&g, P0), (0, 0));
}

// Recruiter

#[test]
fn recruiter_gives_a_villager_a_coin_of_the_cost() {
    let piles = ["Recruiter", "Familiar", "Transmute", "Overlord", "Silk Merchant"];
    for (c, want) in [
        (id::PROVINCE, (0, 8)),
        (id::SILVER, (0, 3)),
        (id::COPPER, (0, 0)),
        (id::FAMILIAR, (0, 3)),
        (id::TRANSMUTE, (0, 0)),
        (id::OVERLORD, (0, 0)),
        (id::SILK_MERCHANT, (1, 5)),
    ] {
        let mut g = game(&piles, &[], &[id::RECRUITER, c], &[id::CURSE, id::CURSE, id::GOLD]);
        let trash = g.count(Loc::Trash, c);
        g.pick(id::RECRUITER);
        assert_eq!(choices(&g).0.len(), 2);
        assert!(!choices(&g).1, "it is no choice whether to");
        g.pick(c);
        for e in windows(&g) {
            assert_eq!((mats(&e, P0), e.size(Loc::Hand(P0))), (want, 2), "{}", c.name());
            assert_eq!(e.count(Loc::Trash, c), trash + 1);
        }
    }
}

#[test]
fn recruiter_reads_the_cost_of_now() {
    let mut g = game(&["Recruiter", "Highway"], &[], &[id::HIGHWAY, id::HIGHWAY, id::RECRUITER, id::ESTATE], &DECK);
    g.pick(id::HIGHWAY);
    g.pick(id::RECRUITER);
    g.pick(id::ESTATE);
    assert_eq!(mats(&g, P0), (0, 1));
    let mut g = game(&["Recruiter", "Highway"], &[], &[id::HIGHWAY, id::HIGHWAY, id::RECRUITER, id::HIGHWAY], &DECK);
    g.pick(id::HIGHWAY);
    g.pick(id::RECRUITER);
    g.pick(id::HIGHWAY);
    assert_eq!(mats(&g, P0), (0, 4));
}

#[test]
fn recruiter_draws_first_and_may_have_nothing_to_trash() {
    let mut g = game(&["Recruiter"], &[], &[id::RECRUITER], &[id::GOLD, id::ESTATE]);
    g.pick(id::RECRUITER);
    assert_eq!(choices(&g), (vec!["Estate", "Gold"], false));
    let mut g = game(&["Recruiter"], &[], &[id::RECRUITER], &[]);
    let trash = g.size(Loc::Trash);
    g.pick(id::RECRUITER);
    assert_eq!((g.size(Loc::Trash), mats(&g, P0), asks_card(&g, id::RECRUITER)), (trash, (0, 0), false));
}

/// Sewers' trash beside it is not Recruiter's.
#[test]
fn recruiter_counts_its_own_trash_alone() {
    let mut g = game(&["Recruiter"], &["Sewers"], &[id::RECRUITER, id::SILVER, id::GOLD], &DECK);
    g.own(P0, id::SEWERS);
    g.pick(id::RECRUITER);
    g.pick(id::SILVER);
    for _ in 0..2 {
        if g.legal().contains(&card(id::SEWERS)) {
            g.pick(id::SEWERS);
        }
    }
    assert!(g.legal().contains(&card(id::GOLD)), "{:?} {:?}", g.asks(), g.legal());
    g.pick(id::GOLD);
    assert_eq!((mats(&g, P0), g.size(Loc::Hand(P0))), ((0, 3), 2));
}

#[test]
fn recruiter_twice_and_not_in_play_and_possessed() {
    for &host in Host::of(id::RECRUITER) {
        let mut g = hosted(host, id::RECRUITER, &[id::SILVER, id::SILVER], &[]);
        g.pick(id::SILVER);
        host.again(&mut g);
        if host.plays() == 2 {
            g.pick(id::SILVER);
        }
        let n = host.plays();
        assert_eq!((mats(&g, P0), g.size(Loc::Hand(P0))), ((0, 3 * n), 2 + n), "{host:?}");
    }
    let mut g = possessed(&["Recruiter"], &[id::RECRUITER, id::SILVER], &DECK);
    g.pick(id::RECRUITER);
    g.pick(id::SILVER);
    assert_eq!((mats(&g, P0), mats(&g, P1)), ((0, 0), (0, 3)));
}

// Sculptor

#[test]
fn sculptor_gains_to_hand_and_pays_for_a_treasure() {
    let piles = ["Sculptor", "Transmute", "Overlord", "Laboratory", "Village", "Smithy", "Harem", "Ducat"];
    let mut g = game(&piles, &[], &[id::SCULPTOR], &DECK);
    g.pick(id::SCULPTOR);
    let want = ["Copper", "Curse", "Ducat", "Estate", "Potion", "Silver", "Smithy", "Village"];
    assert_eq!(choices(&g), (want.to_vec(), false));
    for (c, villagers) in [(id::SILVER, 1), (id::COPPER, 1), (id::SMITHY, 0), (id::ESTATE, 0), (id::CURSE, 0)] {
        let mut g = g;
        let pile = g.count(Loc::Supply, c);
        g.pick(c);
        assert_eq!((g.count(Loc::Hand(P0), c), g.size(Loc::Discard(P0))), (1, 0), "{}", c.name());
        assert_eq!((mats(&g, P0), g.count(Loc::Supply, c)), ((0, villagers), pile - 1), "{}", c.name());
        assert_eq!(g.seen(P1, Loc::Hand(P0), c), 1);
    }
}

#[test]
fn sculptor_reads_the_cost_of_now() {
    let mut g = game(&["Sculptor", "Highway", "Laboratory", "Harem"], &[], &[id::HIGHWAY, id::SCULPTOR], &DECK);
    g.pick(id::HIGHWAY);
    g.pick(id::SCULPTOR);
    let names = choices(&g).0;
    assert!(names.contains(&"Laboratory") && names.contains(&"Duchy") && !names.contains(&"Harem"), "{names:?}");
    g.pick(id::LABORATORY);
    assert_eq!(mats(&g, P0), (0, 0));
}

/// A gained card that does something when gained does it, wherever it goes: a second Experiment to
/// the discard pile, the tokens of a Silk Merchant; a Watchtower that moves the Silver does not
/// take the Villager away.
#[test]
fn sculptor_beside_what_the_gain_does() {
    let mut g = game(&["Sculptor", "Experiment", "Silk Merchant"], &[], &[id::SCULPTOR], &DECK);
    g.pick(id::SCULPTOR);
    let mut a = g;
    a.pick(id::EXPERIMENT);
    let at = |g: &Game, l| g.count(l, id::EXPERIMENT);
    assert_eq!((at(&a, Loc::Hand(P0)), at(&a, Loc::Discard(P0)), mats(&a, P0)), (1, 1, (0, 0)));
    g.pick(id::SILK_MERCHANT);
    assert_eq!((mats(&g, P0), g.count(Loc::Hand(P0), id::SILK_MERCHANT)), ((1, 1), 1));

    let mut g = game(&["Sculptor", "Watchtower"], &[], &[id::SCULPTOR, id::WATCHTOWER], &DECK);
    let trash = g.count(Loc::Trash, id::SILVER);
    g.pick(id::SCULPTOR);
    g.pick(id::SILVER);
    let ends = windows(&g);
    assert!(ends.iter().any(|e| e.count(Loc::Trash, id::SILVER) > trash));
    assert!(ends.iter().any(|e| e.size(Loc::Deck(P0)) == 13));
    assert!(ends.iter().all(|e| mats(e, P0) == (0, 1)));
}

#[test]
fn sculptor_twice_not_in_play_and_with_no_pile() {
    for &host in Host::of(id::SCULPTOR) {
        let mut g = hosted(host, id::SCULPTOR, &[], &[]);
        g.pick(id::SILVER);
        host.again(&mut g);
        if host.plays() == 2 {
            g.pick(id::SILVER);
        }
        let n = host.plays();
        assert_eq!((mats(&g, P0), g.count(Loc::Hand(P0), id::SILVER) as u16), ((0, n), n), "{host:?}");
    }
    let mut g = game(&["Sculptor"], &[], &[id::SCULPTOR, id::SCULPTOR], &DECK);
    for c in [id::COPPER, id::CURSE, id::ESTATE, id::SILVER] {
        let n = g.count(Loc::Supply, c);
        g.drain(c, n);
    }
    g.pick(id::SCULPTOR);
    assert_eq!((g.size(Loc::Hand(P0)), mats(&g, P0), asks_card(&g, id::SCULPTOR)), (1, (0, 0), false));
}

// Villain

fn villain(piles: &[&str], hand: &[CardId]) -> Game {
    let mut g = game(&[&["Villain"], piles].concat(), &[], &[id::VILLAIN], &DECK);
    g.arrange(P1, hand, &DECK, &[], &[]);
    g
}

const FIVE: [CardId; 5] = [id::COPPER, id::ESTATE, id::SILVER, id::CURSE, id::GOLD];

/// Costs in Potion or Debt alone are no two coins; a Familiar's three are.
#[test]
fn villain_shows_a_hand_with_no_such_card() {
    let mut g = villain(
        &["Transmute", "Overlord"],
        &[id::COPPER, id::CURSE, id::TRANSMUTE, id::OVERLORD, id::COPPER, id::COPPER],
    );
    g.pick(id::VILLAIN);
    assert!(!asks_card(&g, id::VILLAIN));
    assert_eq!((g.size(Loc::Hand(P1)), g.known(P0, Loc::Hand(P1)), g.size(Loc::Discard(P1))), (6, 6, 0));

    let mut g = villain(&["Familiar"], &[id::COPPER, id::CURSE, id::FAMILIAR, id::COPPER, id::COPPER]);
    g.pick(id::VILLAIN);
    answer(&mut g, id::VILLAIN, id::FAMILIAR);
    assert_eq!(g.count(Loc::Discard(P1), id::FAMILIAR), 1);
    assert_eq!(g.known(P0, Loc::Hand(P1)), 0);
}

#[test]
fn villain_reads_the_cost_of_now() {
    let mut g = game(&["Villain", "Highway"], &[], &[id::HIGHWAY, id::VILLAIN], &DECK);
    g.arrange(P1, &[id::ESTATE, id::ESTATE, id::COPPER, id::COPPER, id::ESTATE], &DECK, &[], &[]);
    g.pick(id::HIGHWAY);
    let mut plain = g;
    g.pick(id::VILLAIN);
    assert_eq!((asks_card(&g, id::VILLAIN), g.known(P0, Loc::Hand(P1)), g.size(Loc::Hand(P1))), (false, 5, 5));
    plain.arrange(P1, &[id::SILVER, id::ESTATE, id::COPPER, id::COPPER, id::ESTATE], &DECK, &[], &[]);
    plain.pick(id::VILLAIN);
    answer(&mut plain, id::VILLAIN, id::SILVER);
    assert_eq!((plain.count(Loc::Discard(P1), id::SILVER), plain.known(P0, Loc::Hand(P1))), (1, 0));
}

/// Twice, a hand of six gives two cards and one of five one; not in play it is the same Attack.
#[test]
fn villain_twice_and_not_in_play() {
    for &host in Host::of(id::VILLAIN) {
        for held in [5, 6] {
            let mut g = Game::new(&["Villain", "Throne Room", "Overlord", "Royal Carriage"]);
            g.arrange(P1, &[id::SILVER; 6][..held], &DECK, &[], &[]);
            let first = match host {
                Host::Throne => id::THRONE_ROOM,
                Host::Overlord => id::OVERLORD,
                _ => id::VILLAIN,
            };
            g.arrange(P0, &[first, id::VILLAIN], &DECK, &[], &[]);
            if host == Host::Carriage {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            g.action_phase();
            g.set_actions(5);
            g.pick(first);
            answer(&mut g, first, id::VILLAIN);
            answer(&mut g, id::VILLAIN, id::SILVER);
            host.again(&mut g);
            answer(&mut g, id::VILLAIN, id::SILVER);
            let hits = if host.plays() == 2 && held == 6 { 2 } else { 1 };
            assert_eq!(g.count(Loc::Discard(P1), id::SILVER), hits, "{host:?} {held}");
            assert_eq!(mats(&g, P0), (2 * host.plays(), 0), "{host:?} {held}");
        }
    }
}

/// A Tunnel that is discarded may bring a Gold.
#[test]
fn villain_sets_off_a_tunnel() {
    let mut g = villain(&["Tunnel"], &[id::TUNNEL, id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
    g.pick(id::VILLAIN);
    answer(&mut g, id::VILLAIN, id::TUNNEL);
    let golds: BTreeSet<_> = windows(&g).iter().map(|e| e.count(Loc::Discard(P1), id::GOLD)).collect();
    assert_eq!(golds, BTreeSet::from([0, 1]));
}

/// The possessed player attacks the possessor and has the Coffers.
#[test]
fn villain_in_a_possessed_turn() {
    let mut g = possessed(&["Villain"], &[id::VILLAIN], &DECK);
    g.arrange(P0, &FIVE, &DECK, &[], &[]);
    g.pick(id::VILLAIN);
    assert_eq!((mats(&g, P0), mats(&g, P1)), ((0, 0), (2, 0)));
    assert_eq!(g.asks().map(|a| a.0), Some(P0));
    g.pick(id::GOLD);
    assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Hand(P0))), (1, 4));
    assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
}

/// The attacker learns the discarded card, not the others; a hand under five tells nothing.
#[test]
fn villain_shows_the_discarded_card_alone() {
    let w = |n: usize| {
        worlds(&["Villain"], id::GOLD, id::SILVER, move |g, x, y| {
            g.arrange(P0, &[id::VILLAIN], &DECK, &[], &[]);
            g.arrange(
                P1,
                &[&[id::ESTATE, x], &[id::COPPER; 5][..n - 2]].concat(),
                &[&DECK[..], &[y]].concat(),
                &[],
                &[],
            );
            g.action_phase();
        })
    };
    unseen(P0, w(5), &[card(id::VILLAIN), card(id::ESTATE)]);
    unseen(P0, w(6), &[card(id::VILLAIN), card(id::ESTATE)]);
    unseen(P0, w(4), &[card(id::VILLAIN)]);
}

// Priest

/// The next trash of `g`'s player this turn, by the Chapel it holds, is worth this much.
fn worth(g: &Game) -> u16 {
    let mut g = *g;
    let (p, coins) = (g.turn().0, g.coins());
    g.to_hand(p, id::CURSE);
    chapel(&mut g, &[id::CURSE]);
    g.coins() - coins
}

#[test]
fn priest_pays_for_each_later_trash_however_it_is_played() {
    for &host in Host::of(id::PRIEST) {
        let mut g = hosted_beside(&["Chapel"], host, id::PRIEST, &[id::ESTATE, id::ESTATE, id::CHAPEL], &[]);
        g.set_actions(9);
        answer(&mut g, id::PRIEST, id::ESTATE);
        assert_eq!(g.coins(), if host == Host::Throne { 4 } else { 2 }, "{host:?}");
        host.again(&mut g);
        answer(&mut g, id::PRIEST, id::ESTATE);
        let n = host.plays();
        assert_eq!(
            (g.coins(), g.count(Loc::Hand(P0), id::ESTATE) as u16),
            (if n == 2 { 6 } else { 2 }, 2 - n),
            "{host:?}"
        );
        assert_eq!(worth(&g), 2 * n, "{host:?}");
    }
}

#[test]
fn priest_pays_for_each_card_of_one_chapel() {
    let hand = [id::PRIEST, id::PRIEST, id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE, id::CURSE, id::GOLD];
    let mut g = game(&["Priest", "Chapel"], &[], &hand, &DECK);
    g.pick(id::PRIEST);
    assert!(!choices(&g).1, "it is no choice whether to");
    g.pick(id::COPPER);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    assert_eq!(g.coins(), 6);
    chapel(&mut g, &[id::ESTATE, id::CURSE, id::GOLD]);
    assert_eq!(g.coins(), 18);
}

/// A card that trashes itself pays once: the second time under Throne Room it is not in play.
#[test]
fn priest_beside_a_card_that_trashes_itself() {
    let piles = ["Priest", "Acting Troupe", "Throne Room", "Band of Misfits"];
    let hand = [id::PRIEST, id::COPPER, id::THRONE_ROOM, id::ACTING_TROUPE, id::ACTING_TROUPE, id::BAND_OF_MISFITS];
    let mut g = game(&piles, &[], &hand, &DECK);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    g.pick(id::ACTING_TROUPE);
    assert_eq!((g.coins(), mats(&g, P0)), (4, (0, 4)));
    let mut again = g;
    g.pick(id::THRONE_ROOM);
    g.pick(id::ACTING_TROUPE);
    assert_eq!((g.coins(), mats(&g, P0)), (6, (0, 12)));
    again.pick(id::BAND_OF_MISFITS);
    again.pick(id::ACTING_TROUPE);
    assert_eq!((again.coins(), mats(&again, P0)), (4, (0, 8)), "nothing was trashed");
}

/// Treasures and purchases after the Action phase: a Crucible's trash, a Victory card trashed from
/// the Supply, a card a Watchtower trashes as it is bought.
#[test]
fn priest_pays_in_the_buy_phase() {
    let piles = ["Priest", "Crucible", "Watchtower", "Souk"];
    let hand = [id::PRIEST, id::COPPER, id::CRUCIBLE, id::ESTATE, id::WATCHTOWER];
    let mut g = game(&piles, &["Salt the Earth"], &hand, &DECK);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    g.until(P0, Phase::Treasure);
    g.pick(id::CRUCIBLE);
    answer(&mut g, id::CRUCIBLE, id::ESTATE);
    assert_eq!(g.coins(), 2 + 2 + 2, "Crucible's two and the Priest's two");
    g.set_buys(3);
    g.until(P0, Phase::Buy);
    let vp = g.vp_tokens()[0];
    g.pick(id::SALT_THE_EARTH);
    answer(&mut g, id::SALT_THE_EARTH, id::PROVINCE);
    assert_eq!((g.coins(), g.vp_tokens()[0]), (6 - 4 + 2, vp + 1));
    let trash = g.count(Loc::Trash, id::COPPER);
    g.pick(id::COPPER);
    let coins: BTreeSet<_> = windows(&g).iter().map(|e| (e.count(Loc::Trash, id::COPPER) - trash, e.coins())).collect();
    assert_eq!(coins, BTreeSet::from([(0, 4), (1, 6)]));
}

/// What the other player trashes in the Priest's turn pays nobody.
#[test]
fn priest_does_not_pay_for_the_other_player_s_trash() {
    let piles = ["Priest", "Old Witch", "Swindler", "Bishop"];
    let hand = [id::PRIEST, id::COPPER, id::OLD_WITCH, id::SWINDLER, id::BISHOP, id::ESTATE];
    let mut g = game(&piles, &[], &hand, &[]);
    g.arrange(P1, &[id::CURSE, id::CURSE, id::ESTATE], &[id::COPPER; 3], &[], &[]);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    let trash = g.size(Loc::Trash);
    let mut a = g;
    a.pick(id::OLD_WITCH);
    a.pick(id::CURSE);
    assert_eq!((a.size(Loc::Trash), a.coins()), (trash + 1, 2));
    let mut b = g;
    b.pick(id::SWINDLER);
    assert_eq!((b.size(Loc::Trash), b.coins()), (trash + 1, 4), "Swindler's own two");
    let mut c = g;
    c.pick(id::BISHOP);
    c.pick(id::ESTATE);
    assert_eq!((c.size(Loc::Trash), c.coins()), (trash + 1, 5), "Bishop's one and the Priest's two");
    c.pick(id::ESTATE);
    assert_eq!((c.size(Loc::Trash), c.coins()), (trash + 2, 5));
}

/// The effect ends with the turn, for its player and the other, and with an extra turn's start.
#[test]
fn priest_s_effect_ends_with_the_turn() {
    for outpost in [false, true] {
        let mut g =
            game(&["Priest", "Chapel", "Outpost"], &[], &[id::PRIEST, id::COPPER, id::OUTPOST, id::CHAPEL], &DECK);
        g.pick(id::PRIEST);
        g.pick(id::COPPER);
        if outpost {
            g.pick(id::OUTPOST);
        }
        assert_eq!(worth(&g), 2);
        for _ in 0..3 {
            g.next_turn();
            g.to_hand(g.turn().0, id::CHAPEL);
            g.action_phase();
            assert_eq!(worth(&g), 0, "turn {:?}", g.turn());
        }
    }
}

/// In a possessed turn the possessed player's trashes pay, also where the card is set aside for
/// the turn; the possessor's own do not.
#[test]
fn priest_in_a_possessed_turn() {
    let hand = [id::PRIEST, id::COPPER, id::CHAPEL, id::ESTATE, id::SILVER];
    let mut g = possessed(&["Priest", "Chapel", "Watchtower"], &hand, &DECK);
    g.set_actions(5);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    assert_eq!(g.coins(), 2);
    chapel(&mut g, &[id::ESTATE]);
    assert_eq!((g.coins(), g.count(Loc::PossessedTrash(P1), id::ESTATE)), (4, 1));
    g.to_hand(P0, id::WATCHTOWER);
    g.until(P1, Phase::Buy);
    g.set_buys(3);
    let (coins, trash) = (g.coins(), g.count(Loc::Trash, id::COPPER));
    g.pick(id::COPPER);
    let ends = windows(&g);
    assert!(ends.iter().any(|e| e.count(Loc::Trash, id::COPPER) > trash), "the possessor's Watchtower");
    assert!(ends.iter().all(|e| e.coins() == coins));
}

/// Each two coins are a gain of their own: the token takes one coin of one of them.
#[test]
fn priest_under_the_minus_coin_token() {
    let hand = [id::PRIEST, id::COPPER, id::CHAPEL, id::COPPER, id::COPPER];
    let mut g = game(&["Priest", "Chapel", "Relic"], &[], &hand, &DECK);
    let mut late = g;
    g.set_tokens(P0, 0, 0, Tokens::MINUS_COIN);
    g.pick(id::PRIEST);
    answer(&mut g, id::PRIEST, id::COPPER);
    assert_eq!((g.coins(), g.tokens(P0).2), (1, 0));
    chapel(&mut g, &[id::COPPER, id::COPPER]);
    assert_eq!(g.coins(), 5);
    late.pick(id::PRIEST);
    answer(&mut late, id::PRIEST, id::COPPER);
    late.set_tokens(P0, 0, 0, Tokens::MINUS_COIN);
    chapel(&mut late, &[id::COPPER, id::COPPER]);
    assert_eq!((late.coins(), late.tokens(P0).2), (2 + 1 + 2, 0));
}

/// Butcher's and Recruiter's trashes pay too, and the coins are there before the gain.
#[test]
fn priest_beside_the_other_trashers_of_the_unit() {
    let hand = [id::PRIEST, id::COPPER, id::BUTCHER, id::RECRUITER, id::ESTATE, id::ESTATE];
    let mut g = game(&["Priest", "Butcher", "Recruiter"], &[], &hand, &DECK);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    g.pick(id::RECRUITER);
    g.pick(id::ESTATE);
    assert_eq!((g.coins(), mats(&g, P0)), (4, (0, 2)));
    g.pick(id::BUTCHER);
    g.pick(id::ESTATE);
    while !asks_card(&g, id::BUTCHER) {
        g.step(g.legal()[0]);
    }
    assert_eq!((g.coins(), mats(&g, P0)), (6, (2, 2)));
}

#[test]
fn priest_shows_the_trashed_card_alone() {
    let w = worlds(&["Priest"], id::GOLD, id::SILVER, |g, x, y| {
        g.arrange(P0, &[id::PRIEST, id::ESTATE, id::COPPER, x], &[&DECK[..], &[y]].concat(), &[], &[]);
        g.action_phase();
    });
    unseen(P1, w, &[card(id::PRIEST), card(id::ESTATE)]);
}

/// Cards trashed at one time pay one by one, and so do cards from the deck and a set of two.
#[test]
fn priest_pays_for_each_card_trashed_at_one_time() {
    let piles = ["Priest", "Forge", "Lookout", "Treasure Map"];
    let hand = [id::PRIEST, id::COPPER, id::COPPER, id::COPPER, id::ESTATE, id::FORGE];
    let mut g = game(&piles, &[], &hand, &DECK);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    g.pick(id::FORGE);
    let mut cards = [id::COPPER, id::COPPER, id::ESTATE];
    cards.sort_by_key(|&c| g.slot(c));
    for c in cards {
        answer(&mut g, id::FORGE, c);
    }
    assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (2 + 3 * 2, 0));

    let hand = [id::PRIEST, id::COPPER, id::TREASURE_MAP, id::TREASURE_MAP, id::LOOKOUT, id::ESTATE];
    let mut g = game(&piles, &[], &hand, &[id::CURSE, id::SILVER, id::GOLD]);
    g.pick(id::PRIEST);
    g.pick(id::COPPER);
    g.pick(id::LOOKOUT);
    g.pick(id::CURSE);
    assert_eq!(g.coins(), 4);
    g.pick(id::SILVER);
    g.pick(id::TREASURE_MAP);
    assert_eq!((g.coins(), g.count(Loc::Deck(P0), id::GOLD)), (8, 5));
}
