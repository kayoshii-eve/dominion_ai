//! One card, one more Action, one coin; then one discard per empty Supply pile, or the whole
//! hand when it is smaller. The draw comes first (Dominion2nd p.13). The discards go together:
//! the number and the top card are public (assumption, Q-0009).

use crate::card::prelude::*;

pub(crate) struct Poacher;

impl Behavior for Poacher {
    const ID: CardId = id::POACHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Poacher>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
    p.pick(DiscardPerEmpty { owner: me.owner() });
}

/// The bound is read when the pick is reached, after the draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardPerEmpty {
    owner: Player,
}

impl Selects<Poacher> for DiscardPerEmpty {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        let n = s.empty_supply_piles().min(held);
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Poacher>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Poacher => enum Frame {
    pick DiscardPerEmpty(DiscardPerEmpty),
});
holds!(DiscardPerEmpty { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn poacher_played(empty: &[(CardId, u8)], hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Poacher"]);
        for &(c, n) in empty {
            g.drain(c, n);
        }
        g.arrange(P0, hand, &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::POACHER);
        g
    }

    /// Dominion2nd p.13: the card is drawn before the discard; no empty pile, no discard.
    #[test]
    fn poacher_draws_and_gives_an_action_and_a_coin_and_discards_nothing_without_an_empty_pile() {
        let g = poacher_played(&[], &[id::POACHER, id::ESTATE]);
        assert_eq!((g.actions(), g.coins()), (1, 1));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// Dominion2nd p.13: one discard per empty Supply pile, the base piles included; the card
    /// just drawn can be one of them. The pick is required, so Stop is refused until the set is
    /// complete, and Duchy, the highest kind, is not a first pick: nothing above it could be the
    /// second discard.
    #[test]
    fn poacher_discards_once_for_each_empty_pile_after_drawing() {
        let mut g = poacher_played(&[(id::CURSE, 10), (id::ESTATE, 8)], &[id::POACHER, id::COPPER, id::DUCHY]);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::POACHER), 0)));
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Gold")]);
        g.refused(Choice::Stop);
        g.refused(card(id::DUCHY));
        g.step(card(id::GOLD));
        assert_eq!(g.size(Loc::Discard(P0)), 2, "the second pick had one choice, which the engine took");
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P0), id::DUCHY)), (1, 1));
        assert_eq!(g.size(Loc::Hand(P0)), 1);
    }

    /// Dominion2nd p.13: two empty piles, two discards, whichever cards are picked first. A hand
    /// of three kinds gives three sets of two, one way each.
    #[test]
    fn every_way_of_picking_discards_one_card_per_empty_pile() {
        let g = poacher_played(&[(id::CURSE, 10), (id::DUCHY, 8)], &[id::POACHER, id::COPPER, id::SILVER]);
        let ends = g.every_end(Asker::Card(id::POACHER));
        for e in &ends {
            assert_eq!((e.size(Loc::Hand(P0)), e.size(Loc::Discard(P0))), (1, 2));
        }
        assert_eq!(ends.len(), 3);
    }

    /// Dominion2nd p.13: more empty piles than cards in hand: the whole hand goes.
    #[test]
    fn poacher_discards_the_whole_hand_when_it_is_short() {
        let g = poacher_played(&[(id::CURSE, 10), (id::ESTATE, 8), (id::DUCHY, 8)], &[id::POACHER]);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::GOLD)), (0, 1));
    }
}
