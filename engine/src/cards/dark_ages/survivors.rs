//! The player looks at the top two cards of the deck, and discards both or puts both back in any
//! order (Dominion-Rules-DarkAges p.10). Two discarded show their number and the one on top
//! (Q-0009).

use crate::card::prelude::*;

pub(crate) struct Survivors;

impl Behavior for Survivors {
    const ID: CardId = id::SURVIVORS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Survivors>, me: Me) {
    let mut p = h.plan();
    p.look_top(me.owner(), 2);
    p.ask(Choose { owner: me.owner() });
}

/// The two put back name the one that goes on top.
modes!(
    pub(crate) enum Both {
        Discard,
        BackAsTheyLie,
        BackSwapped,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Survivors> for Choose {
    type Answer = Both;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Both) -> bool {
        let looked = s.looked(self.owner);
        let differ = looked == 2 && s.known_top(self.owner, 0) != s.known_top(self.owner, 1);
        looked > 0 && (a != Both::BackSwapped || differ)
    }

    /// Both orders are put back by the same move, so that the other player learns that the cards
    /// are back and not which answer it was.
    fn resume(self, h: Hook<'_, Survivors>, a: Both) {
        let there = h.state().looked(self.owner);
        let on_top = h.state().known_top(self.owner, u8::from(a == Both::BackSwapped));
        let mut p = h.plan();
        if a == Both::Discard {
            p.discard_top(self.owner, there);
        } else if let Some(card) = on_top.filter(|_| there == 2) {
            p.place_known(self.owner, card, 0, 2);
        }
    }
}

frames!(Survivors => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const ASK: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::SURVIVORS), 0));
    const DISCARD: Choice = Choice::Mode(0);
    const BACK: Choice = Choice::Mode(1);
    const SWAPPED: Choice = Choice::Mode(2);

    fn played(top: &[CardId], rest: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Cultist"]);
        g.arrange(P0, &[id::SURVIVORS], top, rest, discard);
        g.action_phase();
        g.play(id::SURVIVORS);
        g
    }

    /// Dominion-Rules-DarkAges p.10: both cards are discarded, or both go back in either order. One
    /// alone cannot be discarded.
    #[test]
    fn both_cards_go_or_both_stay_in_either_order() {
        let g = played(&[id::GOLD, id::ESTATE, id::COPPER], &[], &[]);
        assert_eq!((g.asks(), g.legal().len()), (ASK, 3));
        let after = |c: Choice| {
            let mut g = g;
            g.step(c);
            assert!(g.past_actions());
            [0, 1].map(|i| g.s.zones.known_top(P0, i).map(|k| g.s.id(k)))
        };
        assert_eq!(after(BACK), [Some(id::GOLD), Some(id::ESTATE)]);
        assert_eq!(after(SWAPPED), [Some(id::ESTATE), Some(id::GOLD)]);
        let mut gone = g;
        gone.step(DISCARD);
        assert_eq!((gone.size(Loc::Discard(P0)), gone.size(Loc::Deck(P0))), (2, 1));
    }

    /// Two of a kind have one order. A deck of one card is looked at with what a shuffle puts under
    /// it; one card in all is looked at alone, and with none nothing is asked.
    #[test]
    fn with_like_cards_or_fewer_than_two() {
        assert_eq!(played(&[id::GOLD, id::GOLD], &[], &[]).legal().len(), 2);
        let mut g = played(&[id::GOLD], &[], &[id::ESTATE]);
        assert_eq!((g.legal().len(), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (3, 2, 0));
        g.step(SWAPPED);
        assert_eq!(g.s.zones.known_top(P0, 0).map(|k| g.s.id(k)), Some(id::ESTATE));
        let mut g = played(&[id::GOLD], &[], &[]);
        assert_eq!(g.legal().len(), 2);
        g.step(DISCARD);
        assert_eq!(g.top_of_discard(P0), Some(id::GOLD));
        assert!(played(&[], &[], &[]).past_actions());
    }

    /// The other player is told that the cards are back and not in which order; of two discarded, the
    /// number and the top (Q-0009).
    #[test]
    fn the_other_player_does_not_learn_the_order() {
        let world = |top: [CardId; 2], c: Choice| {
            let mut g = played(&[&top[..], &[id::COPPER; 3]].concat(), &[], &[]);
            g.step(c);
            g.s.observe(P1)
        };
        let kept = world([id::GOLD, id::ESTATE], BACK);
        assert_eq!(kept, world([id::GOLD, id::ESTATE], SWAPPED));
        assert_eq!(kept, world([id::ESTATE, id::GOLD], BACK));
        let mut g = played(&[id::GOLD, id::ESTATE, id::COPPER], &[], &[]);
        g.step(DISCARD);
        let seen: u8 = [id::GOLD, id::ESTATE].map(|c| g.seen(P1, Loc::Discard(P0), c)).iter().sum();
        assert_eq!(seen, 1);
    }
}
