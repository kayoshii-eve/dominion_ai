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
            SecondMode::TrashHand => p.then(TrashRest { owner }),
            SecondMode::Duchy => {
                if let Some(duchy) = duchy {
                    p.gain(owner, duchy, GainTo::Discard);
                }
            }
        }
    }
}

/// The whole hand, one card a step: nothing this engine runs can tell that from all at once,
/// and a window for each card of a large hand at once would pass the frame stack with Tomb.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashRest {
    owner: Player,
}

impl Then<Count> for TrashRest {
    fn resume(self, h: Hook<'_, Count>) {
        let hand = Loc::Hand(self.owner);
        let mut next = None;
        h.state().each_kind(hand, &mut |k| next = next.or(Some(k)));
        let Some(card) = next else { return };
        let mut p = h.plan();
        p.trash(self.owner, card, hand);
        p.then(self);
    }
}

frames!(Count => enum Frame {
    ask First(First),
    pick Discard(Discard),
    ask Topdeck(Topdeck),
    ask Second(Second),
    then TrashRest(TrashRest),
});
holds!(First { owner });
holds!(Discard { owner });
holds!(Topdeck { owner });
holds!(Second { owner });
holds!(TrashRest { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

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
}
