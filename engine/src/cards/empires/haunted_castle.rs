//! Two points. Gained in its gainer's own turn, it brings a Gold, and the other player, with five
//! cards in hand or more, puts two of them onto the deck (Dominion-Empires-Rules p.5, p.7). No
//! Attack.

use crate::card::prelude::*;

pub(crate) struct HauntedCastle;

impl Behavior for HauntedCastle {
    const ID: CardId = id::HAUNTED_CASTLE;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    2
}

/// A possessor gains in the possessed player's turn, so nothing happens then.
fn gained(h: Hook<'_, HauntedCastle>, f: Fired) {
    let s = h.state();
    let (own, gold) = (s.turn_player() == f.player, s.slot_of(id::GOLD));
    let mut p = h.plan();
    if own {
        if let Some(gold) = gold {
            p.gain(f.player, gold, GainTo::Discard);
        }
        p.then(Haunt { victim: f.player.other() });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Haunt {
    victim: Player,
}

impl Then<HauntedCastle> for Haunt {
    fn resume(self, h: Hook<'_, HauntedCastle>) {
        let full = h.hand_size(self.victim) >= 5;
        let mut p = h.plan();
        if full {
            p.ask(PutBack { victim: self.victim, left: 2 });
        }
    }
}

/// Which cards and in which order is the victim's to choose, and only the victim sees them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    victim: Player,
    left: u8,
}

impl Decide<HauntedCastle> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn resume(self, h: Hook<'_, HauntedCastle>, card: Slot) {
        let mut p = h.plan();
        p.topdeck(self.victim, card);
        if self.left > 1 {
            p.ask(PutBack { left: self.left - 1, ..self });
        }
    }
}

frames!(HauntedCastle => enum Frame {
    then Haunt(Haunt),
    ask PutBack(PutBack),
});
holds!(Haunt { victim });
holds!(PutBack { victim, left });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn bought(p1: &[CardId]) -> Game {
        let mut g = Game::new(&["Humble Castle", "Moat"]);
        g.arrange(P0, &[id::GOLD, id::GOLD], &[], &[], &[]);
        g.arrange(P1, p1, &[id::ESTATE], &[], &[]);
        for c in [id::HUMBLE_CASTLE, id::CRUMBLING_CASTLE, id::SMALL_CASTLE] {
            g.drain(c, 1);
        }
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.set_buys(2);
        g.step(card(id::HAUNTED_CASTLE));
        g
    }

    /// Empires p.5: a Gold, and a hand of five puts two cards onto the deck, the last one on top. The
    /// gainer learns neither, and a Moat is no answer.
    #[test]
    fn a_gold_and_two_cards_of_a_full_hand_go_onto_the_deck() {
        let hand = [id::MOAT, id::GOLD, id::SILVER, id::COPPER, id::COPPER];
        let mut g = bought(&hand);
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::HAUNTED_CASTLE), 1)));
        g.step(card(id::SILVER));
        g.step(card(id::GOLD));
        assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Deck(P1))), (3, 3));
        assert_eq!([0, 1].map(|i| g.s.known_top(P1, i).map(|k| g.s.id(k))), [Some(id::GOLD), Some(id::SILVER)]);
        assert_eq!([id::GOLD, id::SILVER].map(|c| g.seen(P0, Loc::Deck(P1), c)), [0, 0]);
    }

    /// The gainer reads the same whichever two cards went back and in whichever order.
    #[test]
    fn the_gainer_does_not_learn_which_cards_went_back() {
        let put_back = |cards: [CardId; 2]| {
            let mut g = bought(&[id::MOAT, id::GOLD, id::SILVER, id::COPPER, id::COPPER]);
            cards.into_iter().for_each(|c| g.step(card(c)));
            g.s
        };
        let first = put_back([id::SILVER, id::GOLD]);
        for other in [[id::GOLD, id::SILVER], [id::COPPER, id::MOAT]] {
            let other = put_back(other);
            assert_eq!(first.observe(P0), other.observe(P0));
            assert_ne!(first.observe(P1), other.observe(P1));
        }
    }

    #[test]
    fn a_hand_of_four_keeps_its_cards() {
        let g = bought(&[id::COPPER; 4]);
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P0), id::GOLD)), (4, 1));
    }
}
