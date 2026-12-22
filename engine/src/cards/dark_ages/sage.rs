//! An Action, then cards are shown from the deck until one costs 3 coins or more; it goes to
//! the hand and the others are discarded (Dominion-Rules-DarkAges p.9).

use crate::card::prelude::*;

pub(crate) struct Sage;

impl Behavior for Sage {
    const ID: CardId = id::SAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Sage>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.reveal_top(me.owner(), 1).after(Shown { owner: me.owner() });
}

/// The cards shown wait in the open group, so a shuffle in the middle does not take them in. When
/// nothing is left to show, the group is discarded and nothing is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Sage> for Shown {
    fn resume(self, h: Hook<'_, Sage>, did: Outcome) {
        let owner = self.owner;
        let hit = did.card.filter(|&c| h.state().cost_of(c).coins >= 3);
        let mut p = h.plan();
        if did.card.is_some() && hit.is_none() {
            return p.reveal_top(owner, 1).after(self);
        }
        if let Some(card) = hit {
            p.aside_to_hand(owner, card);
        }
        p.discard_aside(owner);
    }
}

frames!(Sage => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn takes_the_first_card_of_cost_3_through_every_host() {
        for &host in Host::of(id::SAGE) {
            let top = [id::COPPER, id::ESTATE, id::SILVER, id::CURSE, id::GOLD];
            let mut g = hosted(host, id::SAGE, &[], &top);
            host.again(&mut g);
            let took = g.count(Loc::Hand(P0), id::SILVER) + g.count(Loc::Hand(P0), id::GOLD);
            assert_eq!(u16::from(took), host.plays(), "{host:?}");
            let passed = g.count(Loc::Discard(P0), id::COPPER) + g.count(Loc::Discard(P0), id::CURSE);
            assert_eq!(u16::from(passed), host.plays(), "{host:?}");
            assert_eq!(g.size(Loc::Aside(P0)), 0);
        }
    }

    /// The deck runs out: the discard pile is shuffled without the cards shown so far.
    #[test]
    fn reshuffles_without_the_cards_shown() {
        let mut g = Game::new(&["Sage"]);
        g.arrange(P0, &[id::SAGE], &[id::COPPER, id::ESTATE], &[], &[id::GOLD]);
        g.action_phase();
        g.play(id::SAGE);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (1, 0, 2));
    }

    #[test]
    fn with_nothing_found_every_card_is_discarded() {
        for (top, discard, total) in [(&[id::COPPER][..], &[id::ESTATE][..], 2), (&[], &[], 0)] {
            let mut g = Game::new(&["Sage"]);
            g.arrange(P0, &[id::SAGE], top, &[], discard);
            g.action_phase();
            g.play(id::SAGE);
            assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (0, 0, total));
        }
    }

    /// The cards shown are public and end where both see them; the cards below are untouched and
    /// unknown: the worlds swap one of them with a card in hand.
    #[test]
    fn the_cards_below_stay_hidden() {
        let w = worlds(&["Sage"], id::GOLD, id::SILVER, |g, x, y| {
            let top = [id::COPPER, id::ESTATE, id::DUCHY, y, id::COPPER];
            g.arrange(P0, &[id::SAGE, x], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::SAGE]));
    }

    /// The cost is the current one: a Village at 3 less the 1 of Cheap is passed over.
    #[test]
    fn a_pile_made_cheaper_is_passed_over() {
        let mut g = Game::traits(&["Sage", "Village"], &[], &[("Cheap", "Village")]);
        g.arrange(P0, &[id::SAGE], &[id::VILLAGE, id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::SAGE);
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.count(Loc::Discard(P0), id::VILLAGE)), (1, 1));
    }

    /// However many cards it passes over, the stack stays within its bound.
    #[test]
    fn a_long_search_keeps_no_frame_a_card() {
        let mut g = Game::new(&["Sage"]);
        let mut top = vec![id::COPPER; 40];
        top.push(id::GOLD);
        g.arrange(P0, &[id::SAGE], &top, &[], &[]);
        g.action_phase();
        g.play(id::SAGE);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0))), (1, 40));
        let (stack, bound) = (g.max.stack, g.bounds(&["Sage"]).0);
        assert!(stack <= bound, "{stack} frames, bound {bound}");
    }
}
