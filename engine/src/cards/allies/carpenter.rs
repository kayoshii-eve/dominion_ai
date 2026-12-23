//! With no Supply pile empty: one Action and a card costing up to four. With one or more empty:
//! a card of the hand is trashed and a card costing up to two more is gained.

use crate::card::prelude::*;

pub(crate) struct Carpenter;

impl Behavior for Carpenter {
    const ID: CardId = id::CARPENTER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The piles are counted when the card is played, each time.
fn play(h: Hook<'_, Carpenter>, me: Me) {
    let owner = me.owner();
    let empty = h.state().empty_supply_piles();
    let mut p = h.plan();
    if empty == 0 {
        p.add_actions(1);
        p.ask(GainUpTo { owner, cap: Cost::coins(4) });
    } else {
        p.ask(TrashOne { owner });
    }
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Carpenter> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Carpenter>, card: Slot) {
        let cap = h.state().cost_of(card).plus(2);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpTo { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    cap: Cost,
}

impl Decide<Carpenter> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Carpenter>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Carpenter => enum Frame {
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
});
holds!(TrashOne { owner });
holds!(GainUpTo { owner } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Carpenter", "Throne Room", "Overlord", "Band of Misfits", "Village", "Smithy"];

    fn ready(hand: &[CardId], drained: bool) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        if drained {
            g.drain(id::VILLAGE, 10);
        }
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    /// No pile empty: an Action and a card up to four, and no trash.
    #[test]
    fn with_no_empty_pile() {
        let mut g = ready(&[id::CARPENTER, id::ESTATE], false);
        g.play(id::CARPENTER);
        assert_eq!(g.actions(), 1);
        g.refused(card(id::DUCHY));
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::Discard(P0), id::SMITHY), g.count(Loc::Hand(P0), id::ESTATE)), (1, 1));
    }

    /// One pile empty: a trash, then up to two more, and no Action.
    #[test]
    fn with_an_empty_pile() {
        let mut g = ready(&[id::CARPENTER, id::ESTATE], true);
        g.play(id::CARPENTER);
        assert_eq!(g.actions(), 0);
        let estates = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::Trash, id::ESTATE), estates + 1);
        g.refused(card(id::DUCHY));
        g.step(card(id::SMITHY));
        assert_eq!(g.count(Loc::Discard(P0), id::SMITHY), 1);
        let g = {
            let mut g = ready(&[id::CARPENTER], true);
            g.play(id::CARPENTER);
            g
        };
        assert_eq!((g.actions(), g.size(Loc::Discard(P0))), (0, 0));
    }

    /// The first play of a Throne Room empties a pile, so the second one trashes.
    #[test]
    fn the_pile_emptied_between_the_plays() {
        let mut g = ready(&[id::THRONE_ROOM, id::CARPENTER, id::ESTATE], false);
        g.drain(id::VILLAGE, 9);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CARPENTER));
        g.step(card(id::VILLAGE));
        g.step(card(id::ESTATE));
        g.step(card(id::SILVER));
        assert_eq!((g.actions(), g.count(Loc::Discard(P0), id::SILVER)), (1, 1));
    }

    #[test]
    fn under_cards_that_play_it() {
        for host in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[host], false);
            g.play(host);
            g.step(card(id::CARPENTER));
            g.step(card(id::SMITHY));
            assert_eq!((g.actions(), g.count(Loc::Discard(P0), id::SMITHY)), (1, 1), "{}", host.name());
        }
    }
}
