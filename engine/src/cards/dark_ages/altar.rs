//! A card in hand goes to the trash, then a card costing up to 5 is gained; the gain happens
//! also when nothing could be trashed (Dominion-Rules-DarkAges p.5).

use crate::card::prelude::*;

pub(crate) struct Altar;

impl Behavior for Altar {
    const ID: CardId = id::ALTAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Altar>, me: Me) {
    let mut p = h.plan();
    p.ask(TrashOne { owner: me.owner() });
    p.ask(Gain { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Altar> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Altar>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

/// Required while a pile offers a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gain {
    owner: Player,
}

impl Decide<Altar> for Gain {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(5))
    }

    fn resume(self, h: Hook<'_, Altar>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Altar => enum Frame {
    ask TrashOne(TrashOne),
    ask Gain(Gain),
});
holds!(TrashOne { owner });
holds!(Gain { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn trashes_then_gains_through_every_host() {
        for &host in Host::of(id::ALTAR) {
            let mut g = hosted(host, id::ALTAR, &[id::ESTATE, id::ESTATE, id::CURSE], &[]);
            for play in 0..host.plays() {
                if play == 1 {
                    host.again(&mut g);
                }
                g.step(card(id::ESTATE));
                g.step(card(id::DUCHY));
            }
            assert_eq!(u16::from(g.count(Loc::Discard(P0), id::DUCHY)), host.plays(), "{host:?}");
        }
    }

    /// With an empty hand it still gains; a card costing 6 is not offered.
    #[test]
    fn gains_with_an_empty_hand() {
        let mut g = Game::new(&["Altar"]);
        g.arrange(P0, &[id::ALTAR], &[], &[], &[]);
        g.action_phase();
        g.play(id::ALTAR);
        g.refused(card(id::GOLD));
        g.refused(Choice::Stop);
        g.step(card(id::DUCHY));
        assert_eq!(g.top_of_discard(P0), Some(id::DUCHY));
    }

    /// Empty piles are not offered; with every pile of 5 or less empty it only trashes. The
    /// third empty pile ends the game when the turn does.
    #[test]
    fn with_nothing_to_gain() {
        let mut g = Game::new(&["Altar", "Village"]);
        for (c, n) in
            [(id::COPPER, 46), (id::SILVER, 40), (id::ESTATE, 8), (id::DUCHY, 8), (id::CURSE, 10), (id::VILLAGE, 10)]
        {
            g.drain(c, n);
        }
        g.arrange(P0, &[id::ALTAR, id::GOLD], &[], &[], &[]);
        g.action_phase();
        g.play(id::ALTAR);
        assert_eq!(
            (g.count(Loc::Trash, id::GOLD), g.size(Loc::Discard(P0)), g.size(Loc::Hand(P0))),
            (1, 0, 1),
            "the turn ended and drew the Altar again"
        );
    }

    #[test]
    fn the_third_empty_pile_ends_the_game() {
        let mut g = Game::new(&["Altar", "Village"]);
        g.drain(id::ESTATE, 8);
        g.drain(id::CURSE, 10);
        g.drain(id::VILLAGE, 9);
        g.arrange(P0, &[id::ALTAR], &[], &[], &[]);
        g.action_phase();
        g.play(id::ALTAR);
        g.step(card(id::VILLAGE));
        assert_eq!(g.s.empty_supply_piles(), 3);
        g.step(Choice::Stop);
        while g.s.decision().is_some() {
            g.step(Choice::Stop);
        }
    }

    #[test]
    fn a_pile_that_costs_a_potion_is_refused() {
        let mut g = Game::new(&["Altar", "Familiar"]);
        g.arrange(P0, &[id::ALTAR, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.play(id::ALTAR);
        assert!(g.legal().contains(&card(id::DUCHY)));
        g.refused(card(id::FAMILIAR));
    }

    /// It gives no Action, and the hand is not shown: the worlds swap a card in hand and one on
    /// the deck.
    #[test]
    fn the_hand_stays_hidden() {
        let w = worlds(&["Altar"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::ALTAR, id::ESTATE, x], &[id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        let mut g = w[0];
        g.play(id::ALTAR);
        assert_eq!(g.actions(), 0);
        alike(P1, w, 1, playing(&[id::ALTAR, id::ESTATE]));
    }
}
