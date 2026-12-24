//! An Action; this card or one of the hand is trashed, and as many cards are looked at as it cost
//! in coins: one goes into the hand and the rest are discarded
//! (`docs/rules/cards/adventures.md`, Raze).

use crate::card::prelude::*;

pub(crate) struct Raze;

impl Behavior for Raze {
    const ID: CardId = id::RAZE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Raze>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.ask(Choose { me });
}

modes!(
    pub(crate) enum Which {
        This,
        FromHand,
    }
);

/// `This` is offered even when the card cannot move: then nothing happens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Raze> for Choose {
    type Answer = Which;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Which) -> bool {
        a == Which::This || s.size(Loc::Hand(self.me.owner())) > 0
    }

    fn resume(self, h: Hook<'_, Raze>, a: Which) {
        let owner = self.me.owner();
        match a {
            Which::This => h.plan().trash_this(self.me).after(Look { owner }),
            Which::FromHand => h.plan().ask(FromHand { owner }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromHand {
    owner: Player,
}

impl Decide<Raze> for FromHand {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Raze>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner)).after(Look { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Look {
    owner: Player,
}

impl After<Raze> for Look {
    fn resume(self, h: Hook<'_, Raze>, did: Outcome) {
        let Some(card) = did.card else { return };
        let n = h.state().cost_of(card).coins;
        if did.moved > 0 && n > 0 {
            let mut p = h.plan();
            p.look_top(self.owner, n);
            p.ask(TakeOne { owner: self.owner, n });
        }
    }
}

/// Required when any card was looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TakeOne {
    owner: Player,
    n: u8,
}

impl Decide<Raze> for TakeOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, self.n))
    }

    fn resume(self, h: Hook<'_, Raze>, card: Slot) {
        let looked = h.state().size(Loc::DeckTop(self.owner, self.n)) as u8;
        let mut p = h.plan();
        p.put_back(self.owner);
        p.place_known(self.owner, card, 0, looked);
        p.then(Rest { owner: self.owner, rest: looked - 1 });
    }
}

/// The card on top goes into the hand and the rest of those looked at are discarded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Rest {
    owner: Player,
    rest: u8,
}

impl Then<Raze> for Rest {
    fn resume(self, h: Hook<'_, Raze>) {
        let mut p = h.plan();
        p.take_looked(self.owner, 1);
        p.discard_top(self.owner, self.rest);
    }
}

frames!(Raze => enum Frame {
    ask Choose(Choose),
    ask FromHand(FromHand),
    after Look(Look),
    ask TakeOne(TakeOne),
    then Rest(Rest),
});
holds!(Choose { me });
holds!(FromHand { owner });
holds!(Look { owner });
holds!(TakeOne { owner, n });
holds!(Rest { owner, rest });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const THIS: Choice = Choice::Mode(0);
    const FROM_HAND: Choice = Choice::Mode(1);
    const TOP: [CardId; 4] = [id::GOLD, id::SILVER, id::ESTATE, id::COPPER];

    fn razing(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&["Raze", "Throne Room"]);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Two cards for itself, which cost two: one is taken and one discarded.
    #[test]
    fn itself_or_a_card_of_the_hand() {
        let mut g = razing(&[id::RAZE], &TOP);
        g.play(id::RAZE);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Discard(P0), id::SILVER)), (1, 1));
        assert_eq!((g.size(Loc::Deck(P0)), g.actions()), (2, 1));
        let mut g = razing(&[id::RAZE, id::ESTATE], &TOP);
        g.play(id::RAZE);
        g.step(FROM_HAND);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.count(Loc::Discard(P0), id::GOLD)), (1, 1));
    }

    /// Nothing is looked at for a card costing nothing, and with an empty hand only itself goes.
    #[test]
    fn a_free_card_shows_nothing() {
        let mut g = razing(&[id::RAZE, id::COPPER], &TOP);
        g.play(id::RAZE);
        g.step(FROM_HAND);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (0, 4));
        let mut g = razing(&[id::RAZE], &[]);
        g.play(id::RAZE);
        assert_eq!(g.size(Loc::Hand(P0)), 0, "no card to look at");
    }

    /// The second play of a Throne Room: itself is gone, a card of the hand can still go.
    #[test]
    fn under_a_throne_room() {
        let mut g = razing(&[id::THRONE_ROOM, id::RAZE, id::DUCHY], &[id::GOLD; 9]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::RAZE));
        g.step(THIS);
        g.step(THIS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 2), "the second trash moves nothing");
    }

    #[test]
    fn each_way_of_playing_it() {
        for &host in Host::of(id::RAZE) {
            let mut g = hosted(host, id::RAZE, &[id::ESTATE], &[id::GOLD; 9]);
            g.step(FROM_HAND);
            assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1, "{host:?}");
        }
    }

    /// The other player sees neither which of the looked-at cards was taken nor the discards
    /// under the pile's top.
    #[test]
    fn the_other_player_does_not_see_the_take() {
        let [a, b] = [id::GOLD, id::SILVER].map(|taken| {
            let mut g = razing(&[id::RAZE, id::PROVINCE], &[id::GOLD, id::SILVER, id::ESTATE]);
            g.play(id::RAZE);
            g.step(FROM_HAND);
            g.step(card(taken));
            g
        });
        assert!(a.s.observe(P0) != b.s.observe(P0));
        assert_eq!(a.size(Loc::Hand(P0)), b.size(Loc::Hand(P0)));
    }
}
