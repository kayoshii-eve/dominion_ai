//! A Prophecy: once it has come true, each Treasure gained brings its gainer a cheaper card, which
//! can be a Treasure in its turn (RisingSun-2024 p.9).

use crate::card::prelude::*;

pub(crate) struct Growth;

impl Behavior for Growth {
    const ID: CardId = id::GROWTH;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Table, optional: false, fire }];
    const WANTS: Option<WantsFn> = Some(wants);
}

fn wants(s: &State, f: &Fired) -> bool {
    let brings = |k: Slot| s.types_of(k).has(Types::TREASURE) && s.any(Loc::Supply, &|c| cheaper(s, c, k));
    f.moved.is_some_and(brings)
}

fn cheaper(s: &State, card: Slot, than: Slot) -> bool {
    s.in_supply(card) && s.cost_of(card).lt(s.cost_of(than))
}

fn fire(h: Hook<'_, Growth>, f: Fired) {
    if let Some(than) = f.moved {
        h.plan().ask(Cheaper { owner: f.player, than });
    }
}

/// Both costs are read when the card is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cheaper {
    owner: Player,
    than: Slot,
}

impl Decide<Growth> for Cheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        cheaper(s, card, self.than)
    }

    fn resume(self, h: Hook<'_, Growth>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Growth => enum Frame {
    ask Cheaper(Cheaper),
});
holds!(Cheaper { owner } cards { than });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::{GainTo, Step};

    const GROWTH: Asker = Asker::Card(id::GROWTH);

    fn game(piles: &[&str]) -> Game {
        let k = Kingdom::from_names(&[&["Poet"], piles].concat(), &["Growth"]).expect("cards the loop runs");
        Game::of(k, Rules::default(), 17)
    }

    /// P0's Buy decision with 8 coins, the Prophecy true when `come` is.
    fn buying(piles: &[&str], come: bool) -> Game {
        let mut g = game(piles);
        g.arrange(P0, &[], &[id::CURSE; 8], &[], &[]);
        if come {
            come_true(&mut g);
        }
        g.until(P0, Phase::Buy);
        g.add_coins(8);
        g
    }

    fn come_true(g: &mut Game) {
        g.set_sun(1);
        g.run_steps(&[Step::TakeSun { player: P0 }]);
    }

    fn gain(player: Player, g: &Game, c: CardId) -> Step {
        Step::Gain { player, card: g.slot(c), to: GainTo::Discard, own: true, bought: false }
    }

    /// A Gold brings a cheaper card, a Silver the next, and a Copper none; another card brings none. Each
    /// is required.
    #[test]
    fn a_treasure_brings_a_cheaper_card_until_none_is_cheaper() {
        let mut g = buying(&["Village"], true);
        g.step(card(id::GOLD));
        assert_eq!(g.asks(), Some((P0, GROWTH, 0)));
        g.accepted(&[id::COPPER, id::SILVER, id::ESTATE, id::DUCHY, id::CURSE, id::POET, id::VILLAGE].map(card));
        g.step(card(id::SILVER));
        g.accepted(&[id::COPPER, id::ESTATE, id::CURSE].map(card));
        g.step(card(id::COPPER));
        assert_eq!([id::GOLD, id::SILVER, id::COPPER].map(|c| g.count(Loc::Discard(P0), c)), [1, 1, 1]);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Treasure)), "the next turn: nothing else came");

        let mut g = buying(&["Village"], true);
        g.step(card(id::GOLD));
        g.step(card(id::DUCHY));
        assert_eq!((g.count(Loc::Discard(P0), id::DUCHY), g.turn().0), (1, P1), "a Duchy brings nothing");

        for (c, come) in [(id::DUCHY, true), (id::GOLD, false)] {
            let mut g = buying(&["Village"], come);
            let had = g.size(Loc::Supply);
            g.step(card(c));
            assert_eq!(g.size(Loc::Supply), had - 1, "{c:?} {come}");
        }
    }

    /// A Potion or Debt in the cost makes a card no cheaper than a Silver.
    #[test]
    fn a_potion_or_debt_is_not_cheaper_than_coins() {
        let mut g = buying(&["Transmute", "Engineer", "Moat"], true);
        g.step(card(id::SILVER));
        g.accepted(&[id::COPPER, id::ESTATE, id::CURSE, id::MOAT].map(card));
    }

    /// Who gains the Treasure gains the card, in the other player's turn too.
    #[test]
    fn it_is_the_gainer_s_in_anybody_s_turn() {
        let mut g = game(&["Village"]);
        come_true(&mut g);
        g.run_steps(&[gain(P1, &g, id::SILVER)]);
        assert_eq!((g.turn().0, g.asks()), (P0, Some((P1, GROWTH, 0))));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P1), id::ESTATE), g.count(Loc::Discard(P0), id::ESTATE)), (1, 0));
    }

    /// What the possessor gains is the possessor's event: a Silver bought in the possessed turn.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_both() {
        let k = Kingdom::from_names(&["Poet", "Possession"], &["Growth"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[], &[id::CURSE; 8], &[], &[]);
        come_true(&mut g);
        g.next_turn();
        g.until(P1, Phase::Buy);
        g.add_coins(3);
        let had = [id::SILVER, id::ESTATE].map(|c| g.s.owned_named(P0, c));
        g.step(card(id::SILVER));
        assert_eq!(g.asks(), Some((P0, GROWTH, 0)));
        g.step(card(id::ESTATE));
        assert_eq!([id::SILVER, id::ESTATE].map(|c| g.s.owned_named(P0, c)), had.map(|n| n + 1));
    }

    /// Beside a Watchtower the gainer picks the order. A Treasure trashed by it has been gained.
    #[test]
    fn it_acts_on_a_treasure_that_a_reaction_took_away() {
        let mut g = buying(&["Watchtower"], true);
        g.to_hand(P0, id::WATCHTOWER);
        g.step(card(id::SILVER));
        g.accepted(&[id::WATCHTOWER, id::GROWTH].map(card));
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::Trash, id::SILVER), g.asks()), (1, Some((P0, GROWTH, 0))));
    }

    /// A chain keeps the window of each Treasure below the next, and a Ducat's trash starts it again by
    /// a Market Square. The bound of the stack holds both.
    #[test]
    fn the_bound_of_the_stack_holds_the_chains() {
        let k = Kingdom::from_names(&["Poet", "Ducat", "Market Square"], &["Growth"]).expect("runs");
        let bound = k.stack_bound();
        let mut g = buying(&["Ducat", "Market Square"], true);
        g.to_hand(P0, id::COPPER);
        g.to_hand(P0, id::MARKET_SQUARE);
        g.step(card(id::GOLD));
        let gone = g.count(Loc::Trash, id::COPPER);
        let first = [id::SILVER, id::DUCAT, id::MARKET_SQUARE, id::COPPER].map(card);
        for _ in 0..40 {
            if g.turn().0 == P1 {
                break;
            }
            let legal = g.legal();
            let next = first.into_iter().chain([Choice::Mode(0), Choice::Stop]).find(|c| legal.contains(c));
            g.step(next.expect("one of them"));
        }
        assert_eq!(
            (g.turn().0, g.count(Loc::Trash, id::COPPER) - gone, g.count(Loc::Discard(P0), id::GOLD)),
            (P1, 1, 2)
        );
        println!("reached {}, bound {bound}", g.max.stack);
        assert!(g.max.stack <= bound);
    }

    /// Buys a Gold with the Prophecy true and `hand` over a deck of `deck`, and answers each question with
    /// the first of `first` it offers. How deep the stack got, and the bound.
    fn deepest(piles: &[&str], more: &[&str], hand: &[CardId], deck: &[CardId], first: &[CardId]) -> (usize, usize) {
        deepest_of(piles, more, hand, deck, first, (17, false), &[])
    }

    /// `deepest` with the game's seed, and `hexes` before the others when it has them. When `lucky`, the
    /// draw of a Rats finds a Market Square whenever the discard pile has one, as a shuffle can leave it.
    fn deepest_of(
        piles: &[&str],
        more: &[&str],
        hand: &[CardId],
        deck: &[CardId],
        first: &[CardId],
        (seed, lucky): (u64, bool),
        hexes: &[CardId],
    ) -> (usize, usize) {
        let k = Kingdom::from_names(&[&["Poet"], piles].concat(), &[&["Growth"], more].concat()).expect("runs");
        let bound = k.stack_bound();
        let mut g = Game::of(k, Rules::default(), seed);
        if !hexes.is_empty() {
            g.set_hexes(hexes);
        }
        if more.contains(&"Sewers") {
            g.own(P0, id::SEWERS);
        }
        let haggler: &[CardId] = if piles.contains(&"Haggler") { &[id::HAGGLER] } else { &[] };
        g.arrange(P0, haggler, &[id::CURSE; 8], &[], &[]);
        come_true(&mut g);
        if !haggler.is_empty() {
            g.action_phase();
            g.play(id::HAGGLER);
        }
        g.until(P0, Phase::Buy);
        g.add_coins(8);
        g.arrange(P0, hand, deck, &[], &[]);
        g.step(card(id::GOLD));
        for _ in 0..3000 {
            let square = |at| g.count(at, id::MARKET_SQUARE) > 0;
            if lucky && square(Loc::Discard(P0)) && !square(Loc::Deck(P0)) {
                g.from_discard_to_top(P0, id::MARKET_SQUARE);
            }
            let legal = g.legal();
            if g.turn().0 != P0 || legal.is_empty() {
                break;
            }
            let first = first.iter().map(|&c| card(c));
            let next = first.chain([Choice::Mode(0), Choice::Stop]).find(|c| legal.contains(c));
            g.step(next.unwrap_or(legal[0]));
        }
        (g.max.stack, bound)
    }

    /// A Skulk's Gold, a Squire's Attack, a Market Square, a Catacombs: each starts the chain anew
    /// inside itself, and the bound holds the deepest stack these scenes reach.
    #[test]
    fn the_bound_holds_the_chains_that_start_anew() {
        let skulk = [id::IDOL, id::SKULK, id::GROWTH, id::COPPER];
        let squire = [id::GROWTH, id::IDOL, id::POTION, id::SILVER, id::SQUIRE, id::WATCHTOWER];
        let square = [id::MARKET_SQUARE, id::GROWTH, id::IDOL, id::RATS, id::WATCHTOWER];
        let long = [
            id::GROWTH,
            id::IDOL,
            id::POTION,
            id::SILVER,
            id::DUCAT,
            id::COPPER,
            id::RATS,
            id::CATACOMBS,
            id::SQUIRE,
            id::ESTATE,
            id::SEWERS,
            id::MARKET_SQUARE,
            id::WATCHTOWER,
        ];
        let tower = [id::WATCHTOWER];
        let squares = [&tower[..], &[id::MARKET_SQUARE; 9]].concat();
        let rats = [&squares[..], &[id::RATS; 18]].concat();
        let all = [&rats[..], &[id::CATACOMBS; 9], &[id::SQUIRE; 9]].concat();
        let coppers = [id::COPPER; 8];
        let few = ["Watchtower", "Market Square", "Rats", "Idol", "Philosopher's Stone", "Ducat"];
        let most = [&few[..5], &["Haggler", "Catacombs", "Squire"]].concat();
        for (piles, more, hand, deck, first, least) in [
            (&["Skulk", "Idol"][..], &[][..], &[][..], &coppers[..], &skulk[..], 33),
            (&["Skulk", "Idol", "Haggler", "Collection"], &[], &[], &coppers, &skulk, 65),
            (&few[..4], &[], &squares, &coppers[..2], &square, 41),
            (
                &["Watchtower", "Squire", "Idol", "Philosopher's Stone", "Ducat"],
                &[],
                &tower,
                &coppers[..2],
                &squire,
                53,
            ),
            (&few, &["Sewers"], &rats, &[id::ESTATE; 2], &long, 85),
            (&most, &["Sewers"], &all, &[id::ESTATE; 2], &long, 130),
        ] {
            let (reached, bound) = deepest(piles, more, hand, deck, first);
            println!("{piles:?} {more:?}: reached {reached}, bound {bound}");
            assert!(least <= reached && reached <= bound, "{piles:?}: reached {reached}, bound {bound}");
        }
    }

    /// The chains that start with a Gold, as many as the pile has: ten Market Squares of the hand, and once
    /// more for each Rats that a Watchtower or Sewers trashes and whose draw brings one back.
    #[test]
    fn the_bound_holds_a_chain_for_nearly_every_gold() {
        let long = [id::GROWTH, id::IDOL, id::RATS, id::SILVER, id::DUCAT, id::COPPER];
        let first = [&long[..], &[id::SEWERS, id::MARKET_SQUARE, id::WATCHTOWER]].concat();
        let squares = [&[id::WATCHTOWER][..], &[id::MARKET_SQUARE; 10]].concat();
        let rats = [&squares[..], &[id::RATS; 10]].concat();
        let few = ["Watchtower", "Market Square", "Rats", "Idol"];
        let marks = [&few[..], &["Haggler", "Collection"]].concat();
        let sewers = ["Watchtower", "Market Square", "Rats", "Idol", "Ducat"];
        for (piles, more, hand, least) in
            [(&few[..], &[][..], &squares, 112), (&marks, &[], &squares, 192), (&sewers, &["Sewers"], &rats, 111)]
        {
            let (reached, bound) = deepest_of(piles, more, hand, &[id::COPPER; 2], &first, (17, true), &[]);
            println!("{piles:?} {more:?}: reached {reached}, bound {bound}");
            assert!(least <= reached && reached <= bound, "{piles:?}: reached {reached}, bound {bound}");
        }
    }

    /// The Hexes one inside another, a Tunnel shown over the others, and Locusts' card: what a Cursed
    /// Village starts anew inside the chain that brought it.
    #[test]
    fn the_bound_holds_the_hexes_inside_one_another() {
        let hexes = [id::GREED, id::PLAGUE, id::LOCUSTS, id::WAR, id::POVERTY];
        let first =
            [id::TUNNEL, id::GROWTH, id::CURSED_VILLAGE, id::MARKET_SQUARE, id::WATCHTOWER, id::GOLD, id::PLATINUM];
        let hand = [&[id::WATCHTOWER][..], &[id::MARKET_SQUARE; 9], &[id::TUNNEL; 7]].concat();
        let mut most = (0, 0);
        for piles in [
            &["Watchtower", "Market Square", "Cursed Village", "Tunnel"][..],
            &["Watchtower", "Market Square", "Cursed Village", "Tunnel", "Collection", "Haggler"],
        ] {
            for seed in 0..60 {
                let reached = deepest_of(piles, &[], &hand, &[id::SILVER; 6], &first, (seed, false), &hexes);
                assert!(reached.0 <= reached.1, "{piles:?} {seed}: {reached:?}");
                most = most.max(reached);
            }
            println!("{piles:?}: (reached, bound) {most:?}");
        }
        assert!(most.0 >= 60, "{most:?}");
    }

    /// Dives with a hand and an order of choices drawn at random, in the kingdoms whose bounds are the
    /// largest and in small ones: none gets past the bound.
    #[test]
    fn dives_stay_under_the_bound() {
        let largest = ["Watchtower", "Market Square", "Rats", "Hunting Grounds", "Squire", "Philosopher's Stone"];
        let kingdoms: [(&[&str], &[&str]); 7] = [
            (&[&largest[..], &["Collection", "Catacombs", "Haggler"]].concat(), &[]),
            (&[&largest[..], &["Collection", "Catacombs", "Farmland"]].concat(), &["Sewers"]),
            (&["Watchtower", "Market Square", "Rats", "Idol"], &[]),
            (&["Watchtower", "Market Square", "Rats", "Idol", "Philosopher's Stone", "Ducat"], &["Sewers"]),
            (&["Watchtower", "Market Square", "Rats", "Cursed Village", "Tunnel", "Idol", "Haggler"], &["Sewers"]),
            (&["Skulk", "Idol", "Haggler", "Collection"], &[]),
            (&["Souk", "Market Square", "Rats", "Ducat", "Farmland", "Cursed Village", "Tunnel"], &["Sewers"]),
        ];
        let mut rng = crate::chance::Rng::new(174);
        for (piles, more) in kingdoms {
            let mut most = (0, 0, Vec::new(), Vec::new());
            for seed in 0..DIVES {
                let named = piles.iter().map(|n| CardId::by_name(n).expect("a card"));
                let mut first: Vec<CardId> = named.clone().collect();
                first.extend([id::GROWTH, id::SILVER, id::COPPER, id::GOLD, id::ESTATE, id::POTION]);
                first.extend(more.contains(&"Sewers").then_some(id::SEWERS));
                for i in (1..first.len()).rev() {
                    first.swap(i, rng.below(i as u32 + 1) as usize);
                }
                let lucky = seed % 2 == 0 && ["Market Square", "Rats"].iter().all(|c| piles.contains(c));
                let mut hand = Vec::new();
                for c in named {
                    let most = [0, 1, 4, if c == id::RATS { 18 } else { 7 }][rng.below(4) as usize];
                    hand.extend(std::iter::repeat_n(c, most));
                }
                let (reached, bound) = deepest_of(piles, more, &hand, &[id::SILVER; 4], &first, (seed, lucky), &[]);
                assert!(reached <= bound, "{piles:?} {more:?} {seed}: reached {reached}, bound {bound}");
                if reached > most.0 {
                    most = (reached, bound, hand, first);
                }
            }
            let names = |v: &[CardId]| v.iter().map(|c| c.name()).collect::<Vec<_>>();
            println!("{piles:?} {more:?}: reached {} of {}", most.0, most.1);
            println!("    DIVE hand {:?} first {:?}", names(&most.2), names(&most.3));
        }
    }

    const DIVES: u64 = 40;

    /// The last Sun taken while the window of a gain is open: that card was gained before (Q-0620).
    #[test]
    fn a_treasure_gained_before_the_last_sun_brings_nothing() {
        let mut g = buying(&["Watchtower"], false);
        g.to_hand(P0, id::WATCHTOWER);
        g.step(card(id::SILVER));
        come_true(&mut g);
        g.accepted(&[card(id::WATCHTOWER), Choice::Stop]);
        g.step(Choice::Stop);
        assert_eq!(g.turn().0, P1);
    }
}
