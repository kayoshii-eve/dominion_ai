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

    /// Dominion2nd p.8, p.13: the card Poacher draws is seen by P0 alone. The worlds swap a
    /// card in P0's hand with the one on top of its deck; P1 cannot tell them apart through
    /// P1's next decision.
    #[test]
    fn the_card_poacher_draws_is_hidden_from_the_other_player() {
        alike(P1, drawing(&["Poacher"], id::POACHER, 1), 1, playing(&[id::POACHER]));
    }

    /// Dominion2nd p.13, p.7: of the cards Poacher discards the other player learns how many
    /// and the top card, not the others.
    #[test]
    fn poacher_shows_the_number_discarded_and_the_top_card_only() {
        let mut g = poacher_played(&[(id::CURSE, 10), (id::DUCHY, 8)], &[id::POACHER, id::COPPER, id::ESTATE]);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Discard(P0)), 2, "the number is public");
        let top = g.top_of_discard(P0).expect("a top card");
        let other = if top == id::COPPER { id::ESTATE } else { id::COPPER };
        assert_eq!((g.seen(P1, Loc::Discard(P0), top), g.seen(P1, Loc::Discard(P0), other)), (1, 0));
    }

    /// Dominion2nd p.13, p.7: the cards Poacher leaves in hand stay hidden from the other player,
    /// the one drawn and the ones held, though the cards discarded are not. A hand of five
    /// Coppers keeps a mark when a private move takes one card from it, so showing the hand before
    /// the discard would pass the check above and fail this one.
    #[test]
    fn poacher_leaves_the_cards_kept_in_hand_hidden_from_the_other_player() {
        let mut hand = vec![id::POACHER, id::ESTATE, id::ESTATE];
        hand.extend([id::COPPER; 5]);
        let mut g = poacher_played(&[(id::CURSE, 10), (id::DUCHY, 8)], &hand);
        g.step(card(id::ESTATE));
        assert_eq!(
            g.asks().map(|a| a.1),
            Some(Asker::Turn(Phase::Treasure)),
            "the second Estate was the only pick left"
        );
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.count(Loc::Hand(P0), id::GOLD)), (5, 1));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0, "P1 knows none of the cards kept");
        assert_eq!(g.known(P1, Loc::Discard(P0)), 1, "and only the top of the discard pile");
    }
}
