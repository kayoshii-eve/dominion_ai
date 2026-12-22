//! Two choices in turn: discard two cards, put one on the deck or gain a Copper; then three
//! coins, trash the hand or gain a Duchy (Dominion-Rules-DarkAges p.5, p.6). Every mode is
//! offered, also one that can do nothing.

use crate::card::prelude::*;

pub(crate) struct Count;

impl Behavior for Count {
    const ID: CardId = id::COUNT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Count>, me: Me) {
    h.plan().ask(First { owner: me.owner() });
}

modes!(
    pub(crate) enum FirstMode {
        DiscardTwo,
        Topdeck,
        Copper,
    }
);
modes!(
    pub(crate) enum SecondMode {
        Coins,
        TrashHand,
        Duchy,
    }
);

fn held(s: &State, owner: Player) -> u8 {
    s.size(Loc::Hand(owner)).min(u8::MAX as u16) as u8
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct First {
    owner: Player,
}

impl Decide<Count> for First {
    type Answer = FirstMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Count>, a: FirstMode) {
        let owner = self.owner;
        let (some, copper) = (held(h.state(), owner) > 0, h.state().slot_of(id::COPPER));
        let mut p = h.plan();
        match a {
            FirstMode::DiscardTwo if some => p.pick(Discard { owner }),
            FirstMode::Topdeck => p.ask(Topdeck { owner }),
            FirstMode::Copper => {
                if let Some(copper) = copper {
                    p.gain(owner, copper, GainTo::Discard);
                }
            }
            FirstMode::DiscardTwo => {}
        }
        p.ask(Second { owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Count> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = held(s, self.owner).min(2);
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Count>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Topdeck {
    owner: Player,
}

impl Decide<Count> for Topdeck {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Count>, card: Slot) {
        h.plan().topdeck(self.owner, card);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Second {
    owner: Player,
}

impl Decide<Count> for Second {
    type Answer = SecondMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Count>, a: SecondMode) {
        let owner = self.owner;
        let duchy = h.state().slot_of(id::DUCHY);
        let mut p = h.plan();
        match a {
            SecondMode::Coins => {
                p.add_coins(3);
            }
            SecondMode::TrashHand => {
                p.trash_hand(owner);
            }
            SecondMode::Duchy => {
                if let Some(duchy) = duchy {
                    p.gain(owner, duchy, GainTo::Discard);
                }
            }
        }
    }
}

frames!(Count => enum Frame {
    ask First(First),
    pick Discard(Discard),
    ask Topdeck(Topdeck),
    ask Second(Second),
});
holds!(First { owner });
holds!(Discard { owner });
holds!(Topdeck { owner });
holds!(Second { owner });

#[cfg(test)]
mod tests {
    use crate::chance::Rng;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const DISCARD: Choice = Choice::Mode(0);
    const TOPDECK: Choice = Choice::Mode(1);
    const COPPER: Choice = Choice::Mode(2);
    const COINS: Choice = Choice::Mode(0);
    const TRASH: Choice = Choice::Mode(1);
    const DUCHY: Choice = Choice::Mode(2);

    /// Answers whatever Count asks until it is done: the mode named, then any card.
    fn finish(g: &mut Game, first: Choice, second: Choice) {
        g.step(first);
        while g.asks().is_some_and(|(_, a, i)| a == Asker::Card(id::COUNT) && i != 3) {
            g.step(g.legal()[0]);
        }
        g.step(second);
    }

    /// Every pair of choices, with a hand of three, one and none.
    #[test]
    fn every_pair_of_choices() {
        for hand in [&[id::ESTATE, id::CURSE, id::GOLD][..], &[id::ESTATE], &[]] {
            for first in [DISCARD, TOPDECK, COPPER] {
                for second in [COINS, TRASH, DUCHY] {
                    let mut g = Game::new(&["Count"]);
                    let held = [&[id::COUNT][..], hand].concat();
                    g.arrange(P0, &held, &[], &[], &[]);
                    g.action_phase();
                    g.play(id::COUNT);
                    finish(&mut g, first, second);
                    let n = hand.len() as u16;
                    let gone = match first {
                        DISCARD => n.min(2),
                        TOPDECK => n.min(1),
                        _ => 0,
                    };
                    let left = if second == TRASH { 0 } else { n - gone };
                    let coins = if second == COINS { 3 } else { 0 };
                    let case = (hand.len(), first, second);
                    assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (left, coins), "{case:?}");
                    assert_eq!(g.size(Loc::Deck(P0)), u16::from(first == TOPDECK && n > 0), "{case:?}");
                    let gained = u16::from(first == COPPER) + u16::from(second == DUCHY);
                    let discarded = if first == DISCARD { gone } else { 0 };
                    assert_eq!(g.size(Loc::Discard(P0)), gained + discarded, "{case:?}");
                }
            }
        }
    }

    #[test]
    fn chooses_again_each_time_through_every_host() {
        for &host in Host::of(id::COUNT) {
            let mut g = hosted(host, id::COUNT, &[], &[]);
            for play in 0..host.plays() {
                if play == 1 {
                    host.again(&mut g);
                }
                finish(&mut g, COPPER, if play == 0 { COINS } else { DUCHY });
            }
            assert_eq!(g.coins(), 3, "{host:?}");
            assert_eq!(u16::from(g.count(Loc::Discard(P0), id::COPPER)), host.plays());
        }
    }

    /// Empty piles give nothing, and the third empty pile can be the Duchy's.
    #[test]
    fn with_empty_piles() {
        let mut g = Game::new(&["Count"]);
        g.drain(id::COPPER, 46);
        g.drain(id::DUCHY, 8);
        g.arrange(P0, &[id::COUNT], &[], &[], &[]);
        g.action_phase();
        g.play(id::COUNT);
        finish(&mut g, COPPER, DUCHY);
        assert_eq!(g.size(Loc::Discard(P0)), 0);
    }

    /// The card put on the deck is its owner's to know, and two cards discarded show one.
    #[test]
    fn what_the_other_player_sees() {
        let [a, b] = [id::GOLD, id::SILVER].map(|put| {
            let mut g = Game::new(&["Count"]);
            g.arrange(P0, &[id::COUNT, id::GOLD, id::SILVER], &[], &[], &[]);
            g.action_phase();
            g.play(id::COUNT);
            g.step(TOPDECK);
            g.step(card(put));
            g.step(COINS);
            g
        });
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        let mut g = Game::new(&["Count"]);
        g.arrange(P0, &[id::COUNT, id::GOLD, id::SILVER], &[], &[], &[]);
        g.action_phase();
        g.play(id::COUNT);
        finish(&mut g, DISCARD, COINS);
        assert_eq!(g.known(P1, Loc::Discard(P0)), 1);
    }

    /// The second choice, trash, after a Copper gained.
    fn trashing(piles: &[&str], landscapes: &[&str], hand: &[CardId], deck: &[CardId]) -> Game {
        let k = Kingdom::from_names(&[&["Count"][..], piles].concat(), landscapes).expect("cards the loop runs");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[&[id::COUNT][..], hand].concat(), deck, &[], &[]);
        g.action_phase();
        g.play(id::COUNT);
        finish(&mut g, COPPER, TRASH);
        g
    }

    /// Dominion-Rules-DarkAges p.3, p.6: the hand goes before anything a trashed card does. The
    /// card a Rats draws stays, and a Market Square trashed with the hand cannot answer.
    #[test]
    fn the_whole_hand_goes_before_the_first_trigger() {
        let g = trashing(&["Rats"], &[], &[id::RATS, id::CURSE], &[id::GOLD, id::SILVER]);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Trash, id::GOLD), g.size(Loc::Hand(P0))), (1, 0, 1));
        let g = trashing(&["Market Square"], &[], &[id::MARKET_SQUARE, id::CURSE, id::CURSE], &[]);
        assert!(g.past_actions(), "asked {:?}", g.asks());
        assert_eq!(g.count(Loc::Trash, id::MARKET_SQUARE), 1);
    }

    /// A Market Square that a trashed Rats draws answers the trash of each other card, also of the
    /// last of several alike.
    #[test]
    fn a_reaction_drawn_answers_any_of_the_cards_trashed() {
        for declined in 0..=3 {
            let hand = [id::RATS, id::CURSE, id::CURSE, id::CURSE];
            let mut g = trashing(&["Rats", "Market Square"], &[], &hand, &[id::MARKET_SQUARE]);
            for _ in 0..declined {
                assert_eq!(offered(&g.legal()), [None, Some("Market Square")]);
                g.step(Choice::Stop);
            }
            g.step(card(id::MARKET_SQUARE));
            assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1, "after {declined}");
        }
    }

    fn in_a_window(g: &Game) -> bool {
        g.asks().is_some_and(|(_, a, i)| matches!(a, Asker::Turn(_)) && i == 1)
    }

    /// Tomb gives a token for each card of a large hand, and the stack keeps a frame a kind.
    #[test]
    fn a_large_hand_under_tomb() {
        let mut hand = vec![id::RATS; 3];
        hand.extend([id::COPPER; 30]);
        hand.extend([id::ESTATE; 5]);
        let mut g = trashing(&["Rats"], &["Tomb"], &hand, &[id::GOLD; 3]);
        while in_a_window(&g) {
            g.step(g.legal()[0]);
        }
        assert_eq!((g.vp_tokens(), g.size(Loc::Hand(P0))), ([38, 0], 3));
        let bound = Kingdom::from_names(&["Count", "Rats"], &["Tomb"]).expect("runs").stack_bound();
        assert!(g.max.stack < 20 && g.max.stack <= bound, "{} frames, bound {bound}", g.max.stack);
    }

    /// With Debt that can be paid off, Tomb's window asks, and by then the whole hand is trashed.
    #[test]
    fn debt_is_paid_after_the_hand_is_gone() {
        let k = Kingdom::from_names(&["Count", "Fishing Village"], &["Tomb"]).expect("runs");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::FISHING_VILLAGE, id::COUNT, id::COPPER, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.set_debt(P0, 1);
        g.play(id::FISHING_VILLAGE);
        let trash = g.size(Loc::Trash);
        g.play(id::COUNT);
        finish(&mut g, COPPER, TRASH);
        assert!(g.legal().contains(&Choice::PAY_DEBT));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Trash) - trash, g.vp_tokens()), (0, 3, [0, 0]));
        g.step(Choice::PAY_DEBT);
        while g.vp_tokens() != [3, 0] {
            g.step(g.legal()[0]);
        }
    }

    /// Under Throne Room the second trash takes what the first one's Rats drew. Between the windows
    /// both players' observations hold.
    #[test]
    fn twice_by_throne_room_under_tomb() {
        let k = Kingdom::from_names(&["Count", "Throne Room", "Rats"], &["Tomb"]).expect("runs");
        let mut g = Game::of(k, Rules { auto_single: false }, 17);
        let hand = [id::THRONE_ROOM, id::COUNT, id::RATS, id::CURSE, id::CURSE, id::CURSE];
        g.arrange(P0, &hand, &[id::ESTATE, id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::COUNT));
        let mut windows = 0;
        for tokens in [4, 5] {
            g.step(COPPER);
            g.step(TRASH);
            assert_eq!(g.size(Loc::Hand(P0)), 0, "every card first");
            while in_a_window(&g) {
                for viewer in [P0, P1] {
                    let o = g.s.observe(viewer);
                    assert!(o.determinize(&mut Rng::new(3)).observe(viewer) == o);
                }
                windows += 1;
                g.step(g.legal()[0]);
            }
            assert_eq!(g.vp_tokens(), [tokens, 0]);
        }
        assert_eq!((windows, g.count(Loc::Trash, id::ESTATE), g.size(Loc::Deck(P0))), (6, 4, 1));
    }
}
