//! One more Action; the player picks a set of hand cards of any size, discards them together,
//! then draws as many. Only the number and the top card are shown to the other player
//! (Dominion2nd p.12; Q-0009).

use crate::card::prelude::*;

pub(crate) struct Cellar;

impl Behavior for Cellar {
    const ID: CardId = id::CELLAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Cellar>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.pick(Discard { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Cellar> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: held }
    }

    /// The number to draw is the selection's size, known before the discard runs.
    fn take(self, h: Hook<'_, Cellar>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.draw(self.owner, n);
        spent
    }
}

frames!(Cellar => enum Frame {
    pick Discard(Discard),
});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn cellar_in_hand(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Cellar"]);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Dominion2nd p.12: the Action comes first; the picked cards are discarded together, and
    /// then as many cards are drawn.
    #[test]
    fn cellar_gives_an_action_then_discards_the_set_at_once_then_draws_as_many() {
        let hand = [id::CELLAR, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE];
        let mut g = cellar_in_hand(&hand, &[id::SILVER, id::GOLD, id::DUCHY], &[]);
        g.play(id::CELLAR);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::CELLAR), 0)));
        assert_eq!(g.actions(), 1, "the Action is there before the pick");
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Discard(P0)), 0, "nothing moves until the set is complete");
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), 2);
        for c in [id::SILVER, id::GOLD] {
            assert_eq!(g.count(Loc::Hand(P0), c), 1, "{} drawn", c.name());
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (4, 1));
    }

    /// Dominion2nd p.12: any number of cards, none included. Stop is always offered, then each
    /// kind in hand from the last pick up; a kind below the last pick, a card not in hand, the
    /// Cellar in play, and a mode are refused.
    #[test]
    fn cellar_offers_stop_and_each_kind_in_hand_from_the_last_pick_up() {
        let hand = [id::CELLAR, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE];
        let mut g = cellar_in_hand(&hand, &[id::GOLD, id::SILVER], &[]);
        g.play(id::CELLAR);
        assert_eq!(offered(&g.legal()), [None, Some("Copper"), Some("Estate")]);
        for c in [card(id::GOLD), card(id::CELLAR), Choice::Mode(0)] {
            g.refused(c);
        }
        g.accepted(&g.legal());
        g.step(card(id::ESTATE));
        assert_eq!(offered(&g.legal()), [None, Some("Estate")], "Copper is below the last pick");
        g.refused(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), 2, "no pick left: the set is complete");
        let mut none = cellar_in_hand(&[id::CELLAR, id::COPPER], &[id::GOLD], &[]);
        none.play(id::CELLAR);
        none.step(Choice::Stop);
        assert_eq!((none.size(Loc::Discard(P0)), none.size(Loc::Hand(P0))), (0, 1), "none discarded, none drawn");
    }

    /// Dominion2nd p.12, p.7: the other player learns how many were discarded and the top card,
    /// not the others, and nothing of the cards drawn.
    #[test]
    fn cellar_shows_the_number_discarded_and_the_top_card_only() {
        let mut g = cellar_in_hand(&[id::CELLAR, id::COPPER, id::ESTATE], &[id::SILVER, id::GOLD], &[]);
        g.play(id::CELLAR);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Discard(P0)), 2, "the number is public");
        let top = g.top_of_discard(P0).expect("a top card");
        let other = if top == id::COPPER { id::ESTATE } else { id::COPPER };
        assert_eq!((g.seen(P1, Loc::Discard(P0), top), g.seen(P1, Loc::Discard(P0), other)), (1, 0));
        assert_eq!((g.seen(P1, Loc::Hand(P0), id::SILVER), g.seen(P1, Loc::Hand(P0), id::GOLD)), (0, 0));
    }

    /// Dominion2nd p.12, p.7: the cards Cellar leaves in hand and the ones it draws stay hidden
    /// from the other player. A hand of five Coppers keeps a mark when a private move takes one
    /// card from it, so showing the hand before the discard would fail this test.
    #[test]
    fn cellar_leaves_the_cards_kept_in_hand_hidden_from_the_other_player() {
        let mut hand = vec![id::CELLAR, id::ESTATE, id::ESTATE];
        hand.extend([id::COPPER; 5]);
        let mut g = cellar_in_hand(&hand, &[id::SILVER, id::SILVER], &[]);
        g.play(id::CELLAR);
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.count(Loc::Hand(P0), id::SILVER)), (5, 2));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0, "P1 knows none of the cards kept or drawn");
    }

    /// Dominion2nd p.8, p.12: the cards Cellar draws are seen by P0 alone, one for each card
    /// discarded. The worlds swap each card drawn, at every position, with a card in P0's hand;
    /// P1 cannot tell them apart through P1's next decision.
    #[test]
    fn the_cards_cellar_draws_are_hidden_from_the_other_player() {
        let w = worlds(&["Cellar"], id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![y, y];
            top.extend([id::COPPER; 16]);
            g.arrange(P0, &[id::CELLAR, id::ESTATE, id::ESTATE, x, x], &top, &[], &[]);
            g.action_phase();
        });
        let asked = alike(P1, w, 1, playing(&[id::CELLAR, id::ESTATE]));
        assert!(asked.contains(&Asker::Card(id::CELLAR)), "{asked:?}");
    }

    /// Dominion2nd p.12, p.8: when the draw needs a shuffle, the cards just discarded are
    /// shuffled in with the rest of the discard pile. The deck is empty and a Gold waits in the
    /// discard pile: Copper and Estate go there first, the three are shuffled, two are drawn and
    /// one stays in the deck.
    #[test]
    fn cellar_shuffles_in_the_cards_it_discarded_when_the_deck_runs_short() {
        let mut g = cellar_in_hand(&[id::CELLAR, id::COPPER, id::ESTATE, id::SILVER], &[], &[id::GOLD]);
        g.play(id::CELLAR);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert!(g.past_actions(), "no card above Estate is left: the set completed");
        assert_eq!([Loc::Hand(P0), Loc::Deck(P0), Loc::Discard(P0)].map(|at| g.size(at)), [3, 1, 0]);
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 1, "the card kept");
        for c in [id::COPPER, id::ESTATE, id::GOLD] {
            assert_eq!(g.count(Loc::Hand(P0), c) + g.count(Loc::Deck(P0), c), 1, "{} shuffled in", c.name());
        }
    }

    /// Dominion2nd p.12, p.8: a card already in the deck is drawn before the discarded cards,
    /// which are shuffled under it only when the deck runs out.
    #[test]
    fn cellar_draws_the_card_left_in_the_deck_before_the_cards_it_discarded() {
        let mut g = cellar_in_hand(&[id::CELLAR, id::COPPER, id::ESTATE], &[id::GOLD], &[]);
        g.play(id::CELLAR);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!([Loc::Hand(P0), Loc::Deck(P0), Loc::Discard(P0)].map(|at| g.size(at)), [2, 1, 0]);
        assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1, "the old deck card first");
        let discarded = [id::COPPER, id::ESTATE].map(|c| (g.count(Loc::Hand(P0), c), g.count(Loc::Deck(P0), c)));
        assert!(discarded == [(1, 0), (0, 1)] || discarded == [(0, 1), (1, 0)], "{discarded:?}");
    }

    /// An empty hand after playing it: the pick has Stop only, which the engine takes, and
    /// nothing moves.
    #[test]
    fn cellar_with_an_empty_hand_discards_and_draws_nothing() {
        let mut g = cellar_in_hand(&[id::CELLAR], &[id::GOLD], &[]);
        g.play(id::CELLAR);
        assert!(g.past_actions());
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (0, 1, 0));
    }
}
