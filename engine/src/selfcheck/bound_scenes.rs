//! The deepest arranged chains against setup's stack bound (`Kingdom::stack_bound`): the hand and the deck
//! are arranged, then every choice is a legal one and no card is moved by hand.

use super::kit::*;
use crate::ids::Types;
use crate::setup::Kingdom;
use crate::turn::Step as TurnStep;

fn held(g: &Game, at: Loc, c: CardId) -> u8 {
    g.s.slot_of(c).map_or(0, |k| g.s.count(at, k))
}

fn first_of(legal: &[Choice], wanted: &[Choice]) -> Choice {
    wanted.iter().copied().find(|c| legal.contains(c)).unwrap_or(legal[0])
}

/// The deepest stack of a chain of Market Squares through a Watchtower and Sewers, begun by a bought Copper
/// after a Priest and a Tiara where the kingdom has them, and the bound: Sewers trashes a Copper from the
/// hand as long as one answers there, and a copy of `drawer` when none is left there to answer.
fn through_sewers(piles: &[&str], drawer: CardId) -> (usize, usize, u8) {
    let k = Kingdom::from_names(&[&["Watchtower", "Market Square", drawer.name()], piles].concat(), &["Sewers"]);
    let k = k.expect("cards the loop runs");
    let bound = k.stack_bound();
    let mut g = Game::of(k, Rules::default(), 17);
    g.own(P0, id::SEWERS);
    let drawers = g.count(Loc::Supply, drawer) as usize;
    let first: Vec<CardId> = [id::PRIEST, id::TIARA].into_iter().filter(|c| piles.contains(&c.name())).collect();
    g.arrange(P0, &[&first[..], &[id::CURSE]].concat(), &[], &[], &[]);
    g.action_phase();
    let settle = |g: &mut Game| {
        while !matches!(g.asks(), Some((_, Asker::Turn(_), 0))) {
            let legal = g.legal();
            g.step(first_of(&legal, &[Choice::Stop]));
        }
    };
    for &c in &first {
        if c == id::TIARA {
            g.until(P0, Phase::Treasure);
        }
        g.play(c);
        settle(&mut g);
    }
    let hand = [&[id::WATCHTOWER][..], &[id::MARKET_SQUARE; 10], &vec![drawer; drawers], &[id::COPPER; 30]].concat();
    g.arrange(P0, &hand, &[], &[], &[]);
    g.until(P0, Phase::Buy);
    g.step(card(id::COPPER));
    let turn = g.s.turn.number;
    while g.s.turn.number == turn && !matches!(g.asks(), None | Some((_, Asker::Turn(_), 0))) {
        let legal = g.legal();
        let squares = held(&g, Loc::Hand(P0), id::MARKET_SQUARE);
        let c = match g.asks().expect("a question").1 {
            Asker::Card(id::SEWERS) if squares == 0 => first_of(&legal, &[card(drawer), card(id::COPPER)]),
            Asker::Card(id::SEWERS) => first_of(&legal, &[card(id::COPPER), card(drawer)]),
            _ => first_of(
                &legal,
                &[card(id::SEWERS), card(id::MARKET_SQUARE), card(id::WATCHTOWER), Choice::Mode(0), Choice::Stop],
            ),
        };
        g.step(c);
    }
    (g.max.stack, bound, held(&g, Loc::Supply, id::GOLD))
}

/// The same with Growth, begun by a second Priest that trashes a `drawer` under a Poet's Way of the Seal and
/// a first Priest. Growth's cards go down through the dearest Treasures. An Inn gained shuffles the Market
/// Squares that have answered into the empty deck, and a `drawer` gained and trashed draws them.
fn through_growth(piles: &[&str], more: &[&str], drawer: CardId) -> (usize, usize, u8) {
    let base = ["Poet", "Watchtower", "Market Square", "Priest", "Inn", drawer.name()];
    let landscapes = [&["Growth", "Way of the Seal", "Cheap"], more].concat();
    let k = Kingdom::from_names(&[&base, piles].concat(), &landscapes).expect("cards the loop runs");
    let k = k.with_trait("Cheap", drawer.name()).expect("an Action pile");
    let bound = k.stack_bound();
    let mut g = Game::of(k, Rules::default(), 17);
    let sewers = more.contains(&"Sewers");
    if sewers {
        g.own(P0, id::SEWERS);
    }
    g.arrange(P0, &[id::POET, id::PRIEST, id::POET, id::CURSE], &[id::CURSE; 8], &[], &[]);
    g.set_sun(1);
    g.run_steps(&[TurnStep::TakeSun { player: P0 }]);
    g.action_phase();
    g.set_actions(9);
    g.play(id::POET);
    g.step(card(id::WAY_OF_THE_SEAL));
    g.play(id::PRIEST);
    g.step(Choice::Stop);
    g.step(card(id::CURSE));
    if sewers {
        g.step(Choice::Stop);
    }
    let junk = if sewers { 25 } else { 0 };
    let hand = [&[id::PRIEST, id::WATCHTOWER, drawer][..], &[id::MARKET_SQUARE; 7], &vec![id::COPPER; junk]].concat();
    g.arrange(P0, &hand, &[id::MARKET_SQUARE; 3], &[], &[]);
    g.set_actions(9);
    g.play(id::PRIEST);
    g.step(Choice::Stop);
    g.step(card(drawer));
    let turn = g.s.turn.number;
    while g.s.turn.number == turn && !matches!(g.asks(), None | Some((_, Asker::Turn(_), 0))) {
        let legal = g.legal();
        let [hand, deck, gone] =
            [Loc::Hand(P0), Loc::Deck(P0), Loc::Discard(P0)].map(|at| held(&g, at, id::MARKET_SQUARE));
        let coins = |c: CardId| g.s.cost_of(g.slot(c)).coins;
        let c = match g.asks().expect("a question").1 {
            Asker::Card(id::GROWTH) => {
                let treasure = |c: &Choice| match *c {
                    Choice::Card(c) if crate::ids::info(c).types.has(Types::TREASURE) => Some(c),
                    _ => None,
                };
                let dearest = legal.iter().filter_map(treasure).max_by_key(|&c| coins(c));
                let wanted = match (hand, deck, gone) {
                    (1, 0, 1..) => Some(id::INN),
                    (0, 1.., _) => Some(drawer),
                    // One Rats draws one: it comes while a Market Square is left to answer Inn's trash.
                    (1, 1.., _) if drawer == id::RATS => Some(drawer),
                    _ => None,
                };
                let wanted =
                    wanted.filter(|&w| legal.contains(&card(w)) && dearest.is_none_or(|d| coins(d) <= coins(w)));
                wanted.or(dearest).map_or(legal[0], card)
            }
            Asker::Card(id::SEWERS) if hand == 0 && deck > 0 => first_of(&legal, &[card(drawer), card(id::COPPER)]),
            Asker::Card(id::SEWERS) => first_of(&legal, &[card(id::COPPER), card(drawer)]),
            Asker::Card(_) => first_of(&legal, &[card(id::MARKET_SQUARE), Choice::Mode(0), Choice::Stop]),
            _ => {
                let order = [id::GROWTH, id::INN, drawer, id::SEWERS, id::MARKET_SQUARE, id::WATCHTOWER].map(card);
                first_of(&legal, &[&order[..], &[Choice::Stop]].concat())
            }
        };
        g.step(c);
    }
    (g.max.stack, bound, held(&g, Loc::Supply, id::GOLD))
}

/// A trashed Cultist draws three cards and a trashed Rats one, and each can be a Market Square that has
/// answered. The chains are arranged as deep as they were found: `least` is what they reached.
#[test]
fn market_squares_drawn_back_stay_within_the_stack_bound() {
    let within = |name: &str, (reached, bound, golds): (usize, usize, u8), least: usize| {
        println!("{name}: {reached} frames, {bound} by setup, {golds} Golds left");
        assert!((least..=bound).contains(&reached), "{name}: {reached} frames, {least} before, {bound} by setup");
    };
    let fives = ["Silver Mine", "Pendant", "Figurine"];
    let deepest = [&fives[..], &["Tiara"]].concat();
    for (drawer, sewers, growth, both) in [(id::CULTIST, 189, 281, 316), (id::RATS, 188, 170, 230)] {
        let name = drawer.name();
        within(&format!("{name}, Sewers"), through_sewers(&["Priest", "Tiara"], drawer), sewers);
        within(&format!("{name}, Growth"), through_growth(&fives, &[], drawer), growth);
        within(&format!("{name}, Growth and Sewers"), through_growth(&deepest, &["Sewers"], drawer), both);
    }
}
