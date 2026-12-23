//! A Project: each time its owner trashes a card in another way, on any turn, they may trash a card
//! from their hand (Dominion-Renaissance-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct Sewers;

impl Behavior for Sewers {
    const ID: CardId = id::SEWERS;
    const WANTS: Option<WantsFn> = Some(wants);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Owned, optional: true, fire }];
}

/// With no card in hand there is nothing to choose, so nothing is asked. The hand is read each
/// time the window lists its sources: a card another effect of the same trash brings counts.
fn wants(s: &State, f: &Fired) -> bool {
    s.size(Loc::Hand(f.player)) > 0
}

fn fire(h: Hook<'_, Sewers>, f: Fired) {
    h.plan().ask(TrashOne { owner: f.player });
}

/// Required: the choice of the source in the window was the "may".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Sewers> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Sewers>, card: Slot) {
        let sewers = h.state().landscape_index(id::SEWERS);
        h.plan().trash_unheard(self.owner, card, Loc::Hand(self.owner), sewers);
    }
}

frames!(Sewers => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    fn game(piles: &[&str], landscapes: &[&str]) -> Game {
        let k = Kingdom::from_names(piles, &[&["Sewers"], landscapes].concat()).expect("cards the loop runs");
        Game::of(k, Rules::default(), 31)
    }

    /// P0 owns Sewers and holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], landscapes: &[&str], hand: &[CardId]) -> Game {
        let mut g = game(piles, landscapes);
        g.own(P0, id::SEWERS);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g
    }

    /// Whether `p` is asked in a window and may pick Sewers or stop.
    fn offered(g: &Game, p: Player) -> bool {
        let asked = g.asks().is_some_and(|(q, by, n)| q == p && n == 1 && matches!(by, Asker::Turn(_)));
        asked && [card(id::SEWERS), Choice::Stop].iter().all(|c| g.legal().contains(c))
    }

    const MONEY: [CardId; 4] = [id::MONEYLENDER, id::COPPER, id::ESTATE, id::SILVER];

    /// A card trashed, its owner may trash one more from the hand, any of them, or not; that one
    /// does not set it off again.
    #[test]
    fn its_owner_may_trash_one_card_more_and_that_one_is_the_last() {
        let mut g = with(&["Moneylender"], &[], &MONEY);
        g.play(id::MONEYLENDER);
        let trash = g.size(Loc::Trash);
        g.step(card(id::COPPER));
        assert!(offered(&g, P0));
        let mut stopped = g;
        stopped.step(Choice::Stop);
        assert_eq!((stopped.size(Loc::Trash), stopped.coins()), (trash + 1, 3));
        g.step(card(id::SEWERS));
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::SEWERS), 0)));
        assert_eq!(g.legal().len(), 2, "one of the two cards, no Stop");
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Hand(P0)), g.coins()), (trash + 2, 1, 3));
        assert!(!offered(&g, P0));
    }

    /// Without the cube nothing is asked, nor with the hand empty after the trash.
    #[test]
    fn no_cube_or_no_card_in_hand_asks_nothing() {
        for (owner, hand) in [(P1, &MONEY[..]), (P0, &[id::MONEYLENDER, id::COPPER])] {
            let mut g = game(&["Moneylender"], &[]);
            g.own(owner, id::SEWERS);
            g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.play(id::MONEYLENDER);
            g.step(card(id::COPPER));
            assert_eq!(g.coins(), 3);
            assert_ne!(g.asks().map(|a| a.2), Some(1), "{owner:?}");
        }
    }

    /// It acts from the moment it is bought: on the Copper a Ducat trashes in the same turn.
    #[test]
    fn it_acts_in_the_turn_it_is_bought() {
        let mut g = game(&["Ducat"], &[]);
        g.buy_phase(P0, &[id::GOLD, id::SILVER]);
        g.set_buys(2);
        g.to_hand(P0, id::COPPER);
        g.to_hand(P0, id::ESTATE);
        g.step(card(id::SEWERS));
        g.step(card(id::DUCAT));
        g.step(card(id::COPPER));
        assert!(offered(&g, P0));
    }

    /// Two cards trashed together are two trashes, each with a card more; Tomb counts all four and
    /// stands in the same windows, in the order the player picks.
    #[test]
    fn each_of_two_cards_trashed_together_gives_a_card_more_and_tomb_hears_all() {
        let hand = [id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE, id::SILVER];
        let mut g = with(&["Chapel"], &["Tomb"], &hand);
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        g.step(Choice::Stop);
        for n in 0..2 {
            // Tomb is mandatory, so the window has no Stop until Tomb has acted.
            assert_eq!(g.legal(), [card(id::SEWERS), card(id::TOMB)], "trash {n}");
            let mut tomb_first = g;
            tomb_first.step(card(id::TOMB));
            assert!(offered(&tomb_first, P0));
            g.step(card(id::SEWERS));
            g.step(card(id::ESTATE));
        }
        assert_eq!((g.vp_tokens(), g.size(Loc::Hand(P0))), ([4, 0], 1));
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 1);
    }

    /// The victim of an Attack trashes, and so may trash one card more, on the other player's turn.
    #[test]
    fn a_victim_s_sewers_acts_on_the_attacker_s_turn() {
        let mut g = game(&["Bandit"], &[]);
        g.own(P1, id::SEWERS);
        g.arrange(P0, &[id::BANDIT], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::CURSE; 5], &[id::SILVER, id::ESTATE, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::BANDIT);
        assert_eq!(g.turn().0, P0);
        assert!(offered(&g, P1));
        g.step(card(id::SEWERS));
        assert_eq!(g.size(Loc::Hand(P1)), 4, "its one kind of card is not asked for");
    }

    /// The card Sewers trashes has its own effects: a Catacombs gains a Ducat, whose owner trashes a
    /// Copper, on which Sewers acts anew.
    #[test]
    fn the_effects_of_the_card_it_trashes_act_and_can_bring_it_back() {
        let piles = ["Moneylender", "Catacombs", "Ducat"];
        let hand = [id::MONEYLENDER, id::COPPER, id::COPPER, id::CATACOMBS, id::CURSE];
        let mut g = with(&piles, &[], &hand);
        g.play(id::MONEYLENDER);
        g.step(card(id::COPPER));
        g.step(card(id::SEWERS));
        g.step(card(id::CATACOMBS));
        assert!(!g.legal().contains(&card(id::SEWERS)), "not on the card it trashed itself");
        g.step(card(id::DUCAT));
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::DUCAT), 0)));
        g.step(card(id::COPPER));
        assert!(offered(&g, P0), "the Copper was trashed by Ducat");
        g.step(card(id::SEWERS));
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (0, 3), "the Curse goes too");
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Buy)));
        let k = Kingdom::from_names(&piles, &["Sewers"]).expect("runs");
        assert!(g.max.stack <= k.stack_bound(), "{} of {}", g.max.stack, k.stack_bound());
    }

    /// A Market Square in hand hears the card Sewers trashed too, which Sewers does not; on the first
    /// card both stand in one window, and Sewers may take the Market Square itself.
    #[test]
    fn a_market_square_answers_the_card_it_trashes() {
        let hand = [id::MONEYLENDER, id::COPPER, id::ESTATE, id::MARKET_SQUARE];
        let mut g = with(&["Moneylender", "Market Square"], &[], &hand);
        g.play(id::MONEYLENDER);
        g.step(card(id::COPPER));
        g.accepted(&[card(id::SEWERS), card(id::MARKET_SQUARE), Choice::Stop]);
        g.step(card(id::SEWERS));
        let mut taken = g;
        g.step(card(id::ESTATE));
        assert!(g.legal().contains(&card(id::MARKET_SQUARE)) && !g.legal().contains(&card(id::SEWERS)));
        g.step(card(id::MARKET_SQUARE));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.coins()), (1, 3));
        taken.step(card(id::MARKET_SQUARE));
        assert_eq!((taken.count(Loc::Discard(P0), id::GOLD), taken.size(Loc::Hand(P0))), (0, 1));
    }

    /// Ten Catacombs in hand, each trashed by Sewers for a Ducat that trashes a Copper: the deepest
    /// chain of the kingdom stays within the bound setup derives.
    #[test]
    fn the_deepest_chain_of_catacombs_and_ducats_stays_within_the_bound() {
        let piles = ["Moneylender", "Catacombs", "Ducat"];
        let hand = [&[id::MONEYLENDER][..], &[id::CATACOMBS; 10], &[id::COPPER; 11]].concat();
        let mut g = with(&piles, &["Tomb"], &hand);
        g.play(id::MONEYLENDER);
        g.step(card(id::COPPER));
        let mut chains = 0;
        while let Some((_, by, n)) = g.asks() {
            if n == 0 && matches!(by, Asker::Turn(_)) {
                break;
            }
            let want = match by {
                Asker::Card(id::SEWERS) => card(id::CATACOMBS),
                Asker::Card(id::DUCAT) => card(id::COPPER),
                Asker::Card(id::CATACOMBS) => card(id::DUCAT),
                _ => card(id::SEWERS),
            };
            chains += u8::from(want == card(id::DUCAT));
            let legal = g.legal();
            g.step(if legal.contains(&want) { want } else { legal[0] });
        }
        let bound = Kingdom::from_names(&piles, &["Sewers", "Tomb"]).expect("runs").stack_bound();
        println!("{chains} levels: {} frames of the bound {bound}", g.max.stack);
        assert_eq!(chains, 10);
        assert!(g.max.stack <= bound, "{} of {bound}", g.max.stack);
    }

    /// In a possessed turn the possessed player's Sewers acts, the possessor decides, and what it
    /// trashes comes back with the rest. The possessor's own does not hear the possessed player.
    #[test]
    fn in_a_possessed_turn_the_possessed_player_s_sewers_acts() {
        for owner in [P0, P1] {
            let mut g = game(&["Possession", "Moneylender"], &[]);
            g.own(owner, id::SEWERS);
            g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.play(id::POSSESSION);
            g.arrange(P1, &MONEY, &[id::COPPER; 12], &[], &[]);
            g.next_turn();
            g.play(id::MONEYLENDER);
            g.step(card(id::COPPER));
            assert_eq!(offered(&g, P1), owner == P1);
            if owner == P1 {
                assert_eq!(g.actor(), Some(P0));
                g.step(card(id::SEWERS));
                g.step(card(id::SILVER));
                assert_eq!(g.size(Loc::PossessedTrash(P1)), 2);
                g.next_turn();
                assert_eq!(g.count(Loc::Discard(P1), id::SILVER) + g.count(Loc::Hand(P1), id::SILVER), 1);
            }
        }
    }

    /// Every way to play a Moneylender sets Sewers off once for each Copper it trashes: Throne
    /// Room, a Reckless pile, a called Royal Carriage, Band of Misfits, Overlord, an Estate under
    /// Inheritance and Way of the Mouse.
    #[test]
    fn each_way_to_play_a_trasher_sets_it_off_once_a_trash() {
        let copper = card(id::COPPER);
        let money = card(id::MONEYLENDER);
        let rest = [id::COPPER, id::COPPER, id::CURSE, id::CURSE, id::CURSE, id::DUCHY];
        let hand = |first: &[CardId]| [first, &rest].concat();
        let ways: [(&str, fn() -> Kingdom, Vec<CardId>, Vec<Choice>, u8); 7] = [
            (
                "Throne Room",
                || Kingdom::from_names(&["Throne Room", "Moneylender"], &["Sewers"]).expect("runs"),
                hand(&[id::THRONE_ROOM, id::MONEYLENDER]),
                vec![card(id::THRONE_ROOM), money],
                2,
            ),
            (
                "Reckless",
                || {
                    let k = Kingdom::from_names(&["Moneylender"], &["Sewers"]).expect("runs");
                    k.with_trait("Reckless", "Moneylender").expect("takes it")
                },
                hand(&[id::MONEYLENDER]),
                vec![money],
                2,
            ),
            (
                "Royal Carriage",
                || Kingdom::from_names(&["Royal Carriage", "Moneylender"], &["Sewers"]).expect("runs"),
                hand(&[id::MONEYLENDER]),
                vec![money],
                2,
            ),
            (
                "Band of Misfits",
                || Kingdom::from_names(&["Band of Misfits", "Moneylender"], &["Sewers"]).expect("runs"),
                hand(&[id::BAND_OF_MISFITS]),
                vec![card(id::BAND_OF_MISFITS), money],
                1,
            ),
            (
                "Overlord",
                || Kingdom::from_names(&["Overlord", "Moneylender"], &["Sewers"]).expect("runs"),
                hand(&[id::OVERLORD]),
                vec![card(id::OVERLORD), money],
                1,
            ),
            (
                "Inheritance",
                || Kingdom::from_names(&["Moneylender"], &["Sewers", "Inheritance"]).expect("runs"),
                hand(&[id::ESTATE]),
                vec![card(id::ESTATE)],
                1,
            ),
            (
                "Way of the Mouse",
                || {
                    let k = Kingdom::from_names(&["Village"], &["Sewers", "Way of the Mouse"]).expect("runs");
                    k.with_mouse("Forager").expect("a card the Way takes")
                },
                hand(&[id::VILLAGE]),
                vec![card(id::VILLAGE), card(id::WAY_OF_THE_MOUSE)],
                1,
            ),
        ];
        for (name, kingdom, hand, script, trashes) in ways {
            let mut g = Game::of(kingdom(), Rules::default(), 7);
            g.own(P0, id::SEWERS);
            g.arrange(P0, &hand, &[id::ESTATE; 6], &[], &[]);
            if name == "Inheritance" {
                g.set_heir(P0, id::MONEYLENDER);
            }
            g.action_phase();
            if name == "Royal Carriage" {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            for c in script {
                if g.legal().contains(&c) {
                    g.step(c);
                }
            }
            for n in 0..trashes {
                g.step(copper);
                assert!(offered(&g, P0), "{name}, trash {n}: {:?} {:?}", g.asks(), g.legal());
                g.step(card(id::SEWERS));
                g.step(card(id::CURSE));
                assert!(!offered(&g, P0), "{name}, trash {n}");
                if name == "Royal Carriage" && n == 0 {
                    g.step(card(id::ROYAL_CARRIAGE));
                }
            }
            assert_eq!(g.count(Loc::Hand(P0), id::CURSE), 3 - trashes, "{name}");
        }
    }

    /// What the hand holds is its owner's alone until the card lies in the trash: P1 sees that P0
    /// may trash and that P0 did not, and cannot tell a Gold from a Silver P0 kept.
    #[test]
    fn the_other_player_sees_the_offer_and_not_the_hand() {
        for last in [Choice::Stop, card(id::SEWERS)] {
            let [mut a, mut b] = worlds_of(id::GOLD, id::SILVER);
            for c in [card(id::MONEYLENDER), card(id::COPPER), last, card(id::COPPER)] {
                assert_eq!(a.s.decision(), b.s.decision(), "{c:?}");
                assert!(a.s.observe(P1) == b.s.observe(P1), "P1 told the worlds apart before {c:?}");
                assert!(a.s.observe(P0) != b.s.observe(P0));
                a.step(c);
                b.step(c);
                if last == Choice::Stop && c == last {
                    break;
                }
            }
            assert!(a.s.observe(P1) == b.s.observe(P1), "{last:?}");
        }

        let mut g = with(&["Moneylender"], &[], &MONEY);
        g.play(id::MONEYLENDER);
        g.step(card(id::COPPER));
        g.step(card(id::SEWERS));
        let before = g.known(P1, Loc::Hand(P0));
        g.step(card(id::SILVER));
        assert_eq!(
            (g.known(P1, Loc::Hand(P0)), g.seen(P1, Loc::Trash, id::SILVER)),
            (before, g.count(Loc::Trash, id::SILVER))
        );
    }

    /// P0 owns Sewers and holds a Moneylender, two Coppers and `x`, with `y` in the deck; the other
    /// world has them the other way round.
    fn worlds_of(x: CardId, y: CardId) -> [Game; 2] {
        [(x, y), (y, x)].map(|(held, below)| {
            let mut g = game(&["Moneylender"], &[]);
            g.own(P0, id::SEWERS);
            g.arrange(
                P0,
                &[id::MONEYLENDER, id::COPPER, id::COPPER, held],
                &[&[below][..], &[id::COPPER; 12]].concat(),
                &[],
                &[],
            );
            g.action_phase();
            g
        })
    }
}
