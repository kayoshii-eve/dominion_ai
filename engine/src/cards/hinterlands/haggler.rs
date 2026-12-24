//! Two coins; for the rest of the turn, each time its player gains a card they bought, they gain
//! a cheaper card that is no Victory card (Hinterlands-2022 p.5).

use crate::card::prelude::*;

pub(crate) struct Haggler;

impl Behavior for Haggler {
    const ID: CardId = id::HAGGLER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Haggler>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.each_time(me.owner(), When::Gain, Bought);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Bought;

impl Later<Haggler> for Bought {
    fn wants(&self, _s: &State, f: &Fired) -> bool {
        f.bought
    }

    fn resume(self, h: Hook<'_, Haggler>, f: Fired) {
        if let Some(bought) = f.moved {
            h.plan().ask(Cheaper { owner: f.player, bought });
        }
    }
}

/// Required while a pile offers such a card. Both costs are read when the card is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cheaper {
    owner: Player,
    bought: Slot,
}

impl Decide<Haggler> for Cheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).lt(s.cost_of(self.bought)) && !s.types_of(card).has(Types::VICTORY)
    }

    fn resume(self, h: Hook<'_, Haggler>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Haggler => enum Frame {
    each Bought(Bought),
    ask Cheaper(Cheaper),
});
holds!(Bought {});
holds!(Cheaper { owner } cards { bought });

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::selfcheck::kit::*;

    /// Every order of every answer after one Duchy is bought with two Hagglers and two Hoards
    /// played: four gains more, two Golds and two Haggler cards, whatever comes first.
    #[test]
    fn two_hagglers_and_two_hoards_act_once_each_on_one_purchase_in_every_order() {
        let mut g = Game::new(&["Haggler", "Hoard", "Village"]);
        g.ask_everything();
        g.arrange(P0, &[id::HAGGLER, id::HAGGLER, id::HOARD, id::HOARD], &[], &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::HAGGLER);
        g.play(id::HAGGLER);
        g.until(P0, Phase::Treasure);
        g.step(card(id::HOARD));
        g.step(card(id::HOARD));
        g.until(P0, Phase::Buy);
        let supply = |g: &Game, c| g.count(Loc::Supply, c);
        let before = (g.size(Loc::Supply), supply(&g, id::GOLD), g.size(Loc::Discard(P0)));
        g.step(card(id::DUCHY));

        // The end of each path: the kinds gained, with how many paths reach it, by the order in
        // which the listeners acted.
        let mut orders: BTreeMap<String, usize> = BTreeMap::new();
        let mut open = vec![(g, String::new())];
        while let Some((g, path)) = open.pop() {
            if g.asks().is_some_and(|(_, by, _)| by == Asker::Turn(Phase::Buy)) && g.legal().contains(&Choice::Stop) {
                assert_eq!(
                    (before.0 - g.size(Loc::Supply), before.1 - supply(&g, id::GOLD)),
                    (5, golds(&path)),
                    "{path}"
                );
                assert_eq!(g.size(Loc::Discard(P0)) - before.2, 5, "{path}");
                *orders.entry(path.replace(['g', 'o'], "")).or_default() += 1;
                continue;
            }
            for c in g.legal() {
                let mut next = g;
                next.step(c);
                let mark = match (g.asks().expect("a decision").1, c) {
                    (Asker::Card(id::HAGGLER), c) if c == card(id::GOLD) => "g",
                    (Asker::Card(id::HAGGLER), _) => "o",
                    (_, c) if c == card(id::HAGGLER) => "H",
                    (_, c) if c == card(id::HOARD) => "D",
                    other => panic!("{path}: {other:?}"),
                };
                open.push((next, path.clone() + mark));
            }
        }
        let paths: usize = orders.values().sum();
        assert_eq!(orders.keys().collect::<Vec<_>>(), ["DDHH", "DHDH", "DHHD", "HDDH", "HDHD", "HHDD"]);
        assert!(paths > 6, "{paths}");
    }

    fn golds(path: &str) -> u8 {
        path.chars().filter(|&c| c == 'D' || c == 'g').count() as u8
    }

    const PILES: [&str; 10] = [
        "Haggler",
        "Hoard",
        "Collection",
        "Village",
        "Port",
        "Throne Room",
        "Royal Carriage",
        "Highway",
        "Band of Misfits",
        "Overlord",
    ];
    const WINDOW: Asker = Asker::Turn(Phase::Buy);
    const PICK: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::HAGGLER), 1));

    /// P0 at the Buy decision with two Buys, once `n` Hagglers and `treasures` are played.
    fn haggling(piles: &[&str], n: usize, treasures: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        let hand = [vec![id::HAGGLER; n], treasures.to_vec()].concat();
        g.arrange(P0, &hand, &[], &[], &[]);
        g.action_phase();
        g.set_actions(n as u8);
        for _ in 0..n {
            g.play(id::HAGGLER);
        }
        for &t in treasures {
            g.until(P0, Phase::Treasure);
            g.step(card(t));
        }
        g.until(P0, Phase::Buy);
        g.set_buys(2);
        g
    }

    /// Hinterlands-2022 p.5: a cheaper card, no Victory card, required; an Estate brings a Copper
    /// or a Curse, a Copper nothing. What it gained brings nothing more.
    #[test]
    fn a_purchase_brings_a_cheaper_card_that_is_no_victory_card() {
        let mut g = haggling(&PILES, 1, &[id::GOLD]);
        assert_eq!(g.coins(), 5);
        g.step(card(id::DUCHY));
        assert_eq!(g.asks(), PICK);
        g.refused(Choice::Stop);
        for c in [id::ESTATE, id::DUCHY, id::HAGGLER, id::GOLD] {
            g.refused(card(c));
        }
        g.accepted(&[id::COPPER, id::CURSE, id::SILVER, id::VILLAGE, id::PORT].map(card));
        g.step(card(id::VILLAGE));
        assert_eq!([id::DUCHY, id::VILLAGE].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        assert_eq!((g.asks(), g.buys()), (Some((P0, WINDOW, 0)), 1), "no second card asked for");

        let mut g = haggling(&PILES, 1, &[]);
        g.step(card(id::ESTATE));
        assert_eq!((g.asks(), offered(&g.legal())), (PICK, vec![Some("Copper"), Some("Curse")]));
        let mut g = haggling(&PILES, 1, &[]);
        g.step(card(id::COPPER));
        assert_eq!((g.asks(), g.size(Loc::Discard(P0))), (Some((P0, WINDOW, 0)), 1));
    }

    /// Hinterlands-2022 p.5: each play counts, whichever card played it, though the Overlord
    /// plays it from the Supply and one Throne Room twice.
    #[test]
    fn each_play_brings_one_card_through_every_host() {
        for &host in Host::of(id::HAGGLER) {
            let mut g = hosted(host, id::HAGGLER, &[id::SILVER], &[]);
            if host.plays() == 2 && host == Host::Carriage {
                host.again(&mut g);
            }
            g.until(P0, Phase::Treasure);
            g.step(card(id::SILVER));
            g.until(P0, Phase::Buy);
            assert_eq!(g.pending(), 1, "{host:?}: equal effects are one entry");
            g.step(card(id::SILVER));
            for n in 0..host.plays() {
                assert_eq!(g.asks(), PICK, "{host:?} {n}");
                g.step(card(id::COPPER));
            }
            assert_ne!(g.asks(), PICK, "{host:?}");
        }
    }

    /// Cheap brings it into Band of Misfits' reach: the effect is P0's though the card stays in the
    /// Supply.
    #[test]
    fn a_band_of_misfits_plays_a_cheap_one() {
        let mut g = Game::traits(&PILES, &["Cheap"], &[("Cheap", "Haggler")]);
        g.arrange(P0, &[id::BAND_OF_MISFITS], &[], &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::HAGGLER));
        g.until(P0, Phase::Buy);
        assert_eq!((g.coins(), g.count(Loc::Supply, id::HAGGLER)), (2, 10));
        g.step(card(id::ESTATE));
        assert_eq!((g.asks(), offered(&g.legal())), (PICK, vec![Some("Copper"), Some("Curse")]));
    }

    /// A Way used in its place makes no effect; on the Reckless pile one play makes two.
    #[test]
    fn a_way_makes_none_and_a_reckless_play_two() {
        let mut g = Game::traits(&["Haggler", "Village"], &["Way of the Ox"], &[]);
        g.arrange(P0, &[id::HAGGLER], &[], &[], &[]);
        g.action_phase();
        g.play(id::HAGGLER);
        g.step(card(id::WAY_OF_THE_OX));
        assert_eq!(g.pending(), 0);

        let mut g = Game::traits(&["Haggler", "Village"], &["Reckless"], &[("Reckless", "Haggler")]);
        g.arrange(P0, &[id::HAGGLER], &[], &[], &[]);
        g.action_phase();
        g.play(id::HAGGLER);
        g.until(P0, Phase::Buy);
        assert_eq!(g.coins(), 4);
        g.set_buys(2);
        g.step(card(id::SILVER));
        g.step(card(id::CURSE));
        assert_eq!(g.asks(), PICK);
        g.step(card(id::CURSE));
        assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 2);
    }

    /// An Event is no card, and the card it gains was not bought (Hinterlands-2022 p.5).
    #[test]
    fn an_event_brings_nothing() {
        let mut g = Game::traits(&["Haggler", "Village"], &["Delve"], &[]);
        g.arrange(P0, &[id::HAGGLER], &[], &[], &[]);
        g.action_phase();
        g.play(id::HAGGLER);
        g.until(P0, Phase::Buy);
        g.step(card(id::DELVE));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.asks()), (1, Some((P0, WINDOW, 0))));
    }

    /// `docs/rules/turn-structure.md` W1: the buyer orders Port's own second Port, Haggler and
    /// Collection. The Port gained for the first is an event of its own: Collection acts on it
    /// again and Haggler, which hears only the card bought, does not.
    #[test]
    fn the_buyer_orders_the_listeners_and_the_card_s_own_trigger() {
        for first in [id::PORT, id::HAGGLER, id::COLLECTION] {
            let mut g = haggling(&PILES, 1, &[id::COLLECTION]);
            g.step(card(id::PORT));
            assert_eq!(offered(&g.legal()), [Some("Port"), Some("Haggler"), Some("Collection")]);
            g.refused(Choice::Stop);
            for next in [first, id::PORT, id::HAGGLER, id::COLLECTION] {
                if g.legal().contains(&card(next)) && g.asks().is_some_and(|(_, by, step)| (by, step) == (WINDOW, 1)) {
                    g.step(card(next));
                }
                if g.asks() == PICK {
                    g.step(card(id::VILLAGE));
                }
            }
            assert_eq!(g.asks(), Some((P0, WINDOW, 0)), "{first:?}");
            assert_eq!([id::PORT, id::VILLAGE].map(|c| g.count(Loc::Discard(P0), c)), [2, 1], "{first:?}");
            assert_eq!(g.vp_tokens(), [3, 0], "{first:?}: two Ports and a Village");
        }
    }

    /// An effect made while a gain's window is open does not act on that gain, whether its card
    /// has an entry in the table already or not; it acts on the gains after it, one inside the
    /// window too.
    #[test]
    fn an_effect_made_after_the_gain_does_not_act_on_it() {
        let made = haggling(&PILES, 0, &[id::COLLECTION]);
        for before in [0, 1] {
            let treasures = [vec![id::COLLECTION; before], vec![id::GOLD]].concat();
            let mut g = haggling(&PILES, 1, &treasures);
            let actions = |g: &Game| g.vp_tokens()[0];
            g.step(card(id::PORT));
            for _ in 0..before {
                g.step(card(id::COLLECTION));
            }
            assert_eq!(actions(&g), before as i16);
            g.listen(&made, id::COLLECTION, crate::turn::When::Gain);
            assert_eq!(offered(&g.legal()), [Some("Port"), Some("Haggler")], "{before}");
            g.step(card(id::PORT));
            assert_eq!(actions(&g), 2 * before as i16 + 1, "the second Port");
            assert_eq!(g.asks(), PICK);
            g.step(card(id::VILLAGE));
            assert_eq!(actions(&g), 3 * before as i16 + 2);
        }
    }

    /// Haggler stays in effect once its card has left play, and ends with the turn.
    #[test]
    fn it_acts_without_its_card_in_play_and_ends_with_the_turn() {
        let mut g = haggling(&PILES, 1, &[id::SILVER]);
        let haggler = g.slot(id::HAGGLER);
        g.run_steps(&[crate::turn::Step::Trash { player: P0, card: haggler, from: Loc::InPlay(P0), unheard: None }]);
        assert_eq!(g.count(Loc::Trash, id::HAGGLER), 1);
        g.step(card(id::SILVER));
        assert_eq!(g.asks(), PICK);
        g.step(card(id::CURSE));
        assert_eq!(g.pending(), 1);
        g.next_turn();
        assert_eq!((g.turn().0, g.pending()), (P1, 0));
        g.buy_phase(P1, &[id::GOLD]);
        g.step(card(id::SILVER));
        assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::HAGGLER)));
    }

    /// `docs/rules/cards/alchemy.md`, Possession 7 and 9: the possessor gains what the possessed
    /// player buys, so none of the possessed player's effects acts, and the possessor has none.
    #[test]
    fn in_a_possessed_turn_none_acts() {
        let mut g = possessed(
            &["Haggler", "Hoard", "Collection", "Village"],
            &[id::HAGGLER, id::HOARD, id::COLLECTION, id::GOLD],
            &[],
        );
        g.play(id::HAGGLER);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        assert_eq!((g.coins(), g.buys(), g.pending()), (9, 2, 3));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), g.asks()), (1, Some((P1, WINDOW, 0))));
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.vp_tokens()), (1, [0, 0]));
        assert_eq!([id::GOLD, id::COPPER, id::CURSE].map(|c| g.count(Loc::Discard(P0), c)), [0, 0, 0]);
    }

    /// P0 at the Buy decision after `actions` and `treasures`, with `buys` Buys and `coins` more
    /// coins.
    fn ready(mut g: Game, actions: &[CardId], treasures: &[CardId], buys: u8, coins: u16) -> Game {
        g.arrange(P0, &[actions, treasures].concat(), &[id::COPPER; 4], &[], &[]);
        g.action_phase();
        g.set_actions(9);
        for &a in actions {
            g.play(a);
        }
        for &t in treasures {
            g.until(P0, Phase::Treasure);
            g.step(card(t));
        }
        g.until(P0, Phase::Buy);
        g.set_buys(buys);
        g.add_coins(coins);
        g
    }

    fn names(g: &Game) -> Vec<&'static str> {
        let mut names: Vec<_> = offered(&g.legal()).into_iter().flatten().collect();
        names.sort_unstable();
        names
    }

    /// Cheaper than a card of 8 Debt is less Debt and no more coins: Copper and Curse alone.
    #[test]
    fn a_debt_card_brings_a_card_of_no_coins() {
        let g = Game::new(&["Haggler", "City Quarter", "Village", "Royal Blacksmith"]);
        let mut g = ready(g, &[id::HAGGLER], &[], 2, 0);
        g.step(card(id::CITY_QUARTER));
        g.step(card(id::HAGGLER));
        assert_eq!((g.asks(), names(&g), g.debt(P0)), (PICK, vec!["Copper", "Curse"], 8));
    }

    /// Cheaper than a Familiar: the same coins without the Potion, and fewer coins with one. The
    /// Vineyard is a Victory card.
    #[test]
    fn a_potion_card_brings_one_with_or_without_a_potion() {
        let g = Game::new(&["Haggler", "Familiar", "University", "Transmute", "Vineyard", "Village", "Smithy"]);
        let mut g = ready(g, &[id::HAGGLER], &[id::POTION], 1, 1);
        g.step(card(id::FAMILIAR));
        assert_eq!(names(&g), ["Copper", "Curse", "Silver", "Transmute", "University", "Village"]);
    }

    /// Both costs are those of the moment: under two Highways nothing is cheaper than an Estate.
    #[test]
    fn under_highways_the_costs_of_now_count() {
        let g = Game::new(&["Haggler", "Highway", "Village", "Smithy", "Port"]);
        let mut g = ready(g, &[id::HAGGLER, id::HIGHWAY, id::HIGHWAY], &[], 2, 9);
        g.step(card(id::ESTATE));
        assert_eq!(g.asks(), Some((P0, WINDOW, 0)));
        g.step(card(id::DUCHY));
        assert_eq!((g.asks(), names(&g)), (PICK, vec!["Copper", "Curse", "Port", "Silver", "Smithy", "Village"]));
    }

    /// An Estate bought under Inheritance is an Action and a Victory card: Hoard, Collection and
    /// Haggler each act on it, and Haggler gives no Estate.
    #[test]
    fn an_inherited_estate_is_heard_by_all_three() {
        let mut g = Game::traits(&["Haggler", "Hoard", "Collection", "Village"], &["Inheritance"], &[]);
        g.set_heir(P0, id::VILLAGE);
        let mut g = ready(g, &[id::HAGGLER], &[id::HOARD, id::COLLECTION], 1, 0);
        let golds = g.count(Loc::Supply, id::GOLD);
        g.step(card(id::ESTATE));
        assert_eq!(names(&g), ["Collection", "Haggler", "Hoard"]);
        g.step(card(id::HAGGLER));
        assert_eq!(names(&g), ["Copper", "Curse"]);
        g.step(card(id::COPPER));
        g.step(card(id::HOARD));
        assert_eq!((g.vp_tokens()[0], golds - g.count(Loc::Supply, id::GOLD)), (1, 1));
    }

    /// The purchase that ends the game brings its cards all the same.
    #[test]
    fn on_the_last_province_they_act_and_the_game_ends() {
        let mut g = Game::new(&["Haggler", "Hoard", "Village"]);
        g.drain(id::PROVINCE, 7);
        let mut g = ready(g, &[id::HAGGLER], &[id::HOARD], 1, 9);
        let golds = g.count(Loc::Supply, id::GOLD);
        g.step(card(id::PROVINCE));
        g.step(card(id::HAGGLER));
        g.step(card(id::GOLD));
        assert_eq!(golds - g.count(Loc::Supply, id::GOLD), 2);
        assert!(g.s.status().over().is_some());
    }

    /// A Lost City Haggler gains draws for the other player in its own window; the bought card's
    /// window goes on after it.
    #[test]
    fn a_trigger_of_the_card_it_gains_acts_inside_the_window() {
        let g = Game::new(&["Haggler", "Hoard", "Lost City", "Collection"]);
        let mut g = ready(g, &[id::HAGGLER], &[id::HOARD, id::COLLECTION], 1, 9);
        let (hand, golds) = (g.size(Loc::Hand(P1)), g.count(Loc::Supply, id::GOLD));
        g.step(card(id::PROVINCE));
        g.step(card(id::HAGGLER));
        g.step(card(id::LOST_CITY));
        assert_eq!(names(&g), ["Collection", "Lost City"]);
        g.step(card(id::COLLECTION));
        assert_eq!(g.size(Loc::Hand(P1)), hand + 1);
        assert_eq!((golds - g.count(Loc::Supply, id::GOLD), g.vp_tokens()[0]), (1, 1));
    }

    /// A Port brings a Port and Haggler's card may be a Village: in every order of the windows
    /// each Collection acts once on each Action gained.
    #[test]
    fn gains_inside_gains_end_the_same_in_every_order() {
        let g = Game::new(&["Haggler", "Collection", "Port", "Lost City", "Village"]);
        let mut g = ready(g, &[id::HAGGLER], &[id::COLLECTION, id::COLLECTION], 1, 9);
        g.ask_everything();
        g.step(card(id::PORT));
        let (mut open, mut ends) = (vec![g], 0);
        while let Some(g) = open.pop() {
            if g.turn().0 == P1 || g.asks().is_some_and(|(_, by, n)| (by, n) == (WINDOW, 0)) {
                let village = g.count(Loc::Supply, id::VILLAGE) == 9;
                assert_eq!(12 - g.count(Loc::Supply, id::PORT), 2);
                assert_eq!(g.vp_tokens()[0], 4 + 2 * i16::from(village));
                ends += 1;
                continue;
            }
            for c in g.legal() {
                let mut n = g;
                n.step(c);
                open.push(n);
            }
        }
        assert!(ends > 20, "{ends}");
    }

    /// With nothing but Victory cards and dearer cards left the effect gains nothing.
    #[test]
    fn with_no_cheaper_card_left_it_gains_nothing() {
        let mut g = haggling(&["Haggler", "Village"], 1, &[]);
        for c in [id::COPPER, id::CURSE] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        let before = g.size(Loc::Supply);
        g.step(card(id::ESTATE));
        assert_eq!((g.turn().0, before - g.size(Loc::Supply)), (P1, 1), "no coins are left");
    }

    /// The gains, their order and the choices are public, and P0's hand stays hidden.
    #[test]
    fn the_other_player_sees_the_gains_and_not_the_hand() {
        let pair = worlds(&PILES, id::ESTATE, id::CURSE, |g, x, y| {
            let hand = [id::HAGGLER, id::HOARD, id::COLLECTION, id::GOLD, x];
            g.arrange(P0, &hand, &[id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        const ORDER: [CardId; 6] = [id::HAGGLER, id::HOARD, id::COLLECTION, id::GOLD, id::PORT, id::VILLAGE];
        alike(P1, pair, 0, playing(&ORDER));
    }
}
