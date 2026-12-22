//! One card and one more Action; then the player looks through the discard pile and may move any
//! card from it to the top of the deck (Dominion2nd p.12). The moved card is shown to the owner
//! only. The top of the discard pile stays unless it is the card that moved, and then the other
//! player sees that it has gone (Q-0004).
//! The look is a step: in a possessed turn the possessor sees the pile it chooses from
//! (Dominion-Alchemy-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Harbinger;

impl Behavior for Harbinger {
    const ID: CardId = id::HARBINGER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Harbinger>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.look_discard(me.owner());
    p.ask(FromDiscard { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromDiscard {
    owner: Player,
}

impl Decide<Harbinger> for FromDiscard {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn resume(self, h: Hook<'_, Harbinger>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().discard_to_deck(self.owner, card);
        }
    }
}

frames!(Harbinger => enum Frame {
    ask FromDiscard(FromDiscard),
});
holds!(FromDiscard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn harbinger_played(discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Harbinger"]);
        g.arrange(P0, &[id::HARBINGER], &[id::COPPER], &[], discard);
        g.action_phase();
        g.play(id::HARBINGER);
        g
    }

    /// Dominion2nd p.12: the card and the Action first; then a card from the discard pile onto
    /// the deck.
    #[test]
    fn harbinger_draws_then_puts_a_card_from_the_discard_pile_onto_the_deck() {
        let mut g = harbinger_played(&[id::GOLD, id::ESTATE]);
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.actions()), (1, 1), "drawn before the ask");
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::HARBINGER), 0)));
        g.step(card(id::GOLD));
        assert_eq!(g.s.known_top(P0, 0), g.s.slot_of(id::GOLD));
        assert_eq!((g.size(Loc::Discard(P0)), g.count(Loc::Discard(P0), id::ESTATE)), (1, 1));
    }

    /// Dominion2nd p.12: optional; any kind in the discard pile. A card elsewhere is refused.
    #[test]
    fn harbinger_offers_stop_and_each_kind_in_the_discard_pile() {
        let mut g = harbinger_played(&[id::GOLD, id::ESTATE]);
        assert_eq!(offered(&g.legal()), [None, Some("Gold"), Some("Estate")]);
        for c in [card(id::COPPER), card(id::SILVER), Choice::Mode(0)] {
            g.refused(c);
        }
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (2, 0));
    }

    /// Dominion2nd p.8, p.9: a card from under the top goes onto the deck known to its owner only,
    /// and the top stays (Q-0004).
    #[test]
    fn harbinger_takes_a_card_from_under_the_top_and_the_top_stays() {
        let mut g = harbinger_played(&[id::GOLD, id::SILVER, id::SILVER, id::SILVER, id::COPPER, id::ESTATE]);
        g.step(card(id::GOLD));
        assert_eq!((g.seen(P0, Loc::Deck(P0), id::GOLD), g.seen(P1, Loc::Deck(P0), id::GOLD)), (1, 0));
        assert_eq!(g.top_of_discard(P0), Some(id::ESTATE));
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::GOLD), 0);
    }

    /// The top's twin (Q-0004): from one pile with two Estates, one of them on top, P0 takes an
    /// Estate or the Gold. An Estate is on top after both, and P1, who knew every card of the
    /// pile, cannot tell which went.
    #[test]
    fn the_other_player_cannot_tell_the_top_s_twin_from_another_card() {
        let [twin, other] = [id::ESTATE, id::GOLD].map(|taken| {
            let mut g = harbinger_played(&[id::SILVER, id::SILVER, id::ESTATE, id::GOLD, id::ESTATE]);
            g.step(card(taken));
            assert_eq!((g.top_of_discard(P0), g.known(P1, Loc::Deck(P0))), (Some(id::ESTATE), 0));
            g
        });
        assert!(twin.s.observe(P1) == other.s.observe(P1));
    }

    /// The last of the top's kind (Q-0004): P1 sees that the Estate has gone from the top and so
    /// knows it on P0's deck, and sees a new top.
    #[test]
    fn the_other_player_sees_the_last_of_the_top_s_kind_go_onto_the_deck() {
        let mut g = harbinger_played(&[id::GOLD, id::ESTATE]);
        g.step(card(id::ESTATE));
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::ESTATE), 1);
        assert_eq!(g.top_of_discard(P0), Some(id::GOLD));
    }

    /// Dominion2nd p.9, p.12: the other player knows of the discard pile only its top card, at
    /// Harbinger's decision and after the move of a card from it; showing the pile before the
    /// move would leave every card of it known; a pile of several of each kind keeps a mark when
    /// a private move takes one card from it.
    #[test]
    fn harbinger_shows_the_other_player_only_the_top_of_the_discard_pile() {
        let mut g = Game::new(&["Harbinger"]);
        let mut discard = vec![id::GOLD];
        discard.extend([id::ESTATE; 3]);
        discard.extend([id::COPPER; 3]);
        discard.push(id::SILVER);
        g.arrange(P0, &[id::HARBINGER], &[id::COPPER], &[], &discard);
        g.hide_discard(P0);
        g.action_phase();
        g.play(id::HARBINGER);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::HARBINGER), 0)));
        assert_eq!(g.known(P1, Loc::Discard(P0)), 1, "the top card, at the decision");
        g.step(card(id::GOLD));
        assert_eq!(g.known(P1, Loc::Discard(P0)), 1, "the top card, after the move");
    }

    /// Dominion2nd p.12, p.9: in its owner's own turn the look through the discard pile is the
    /// owner's alone. The worlds swap a card under the top of P0's discard pile with one deep in
    /// P0's deck; P1 cannot tell them apart at Harbinger's decision or after it, through P1's
    /// next decision.
    #[test]
    fn the_other_player_learns_nothing_from_the_look_through_the_discard_pile() {
        let w = worlds(&["Harbinger"], id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![id::COPPER; 10];
            top.push(y);
            g.arrange(
                P0,
                &[id::HARBINGER, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &top,
                &[],
                &[id::ESTATE, x, id::COPPER],
            );
            g.hide_discard(P0);
            g.action_phase();
        });
        let asked = alike(P1, w, 1, playing(&[id::HARBINGER]));
        assert!(asked.contains(&Asker::Card(id::HARBINGER)), "{asked:?}");
    }

    /// An empty discard pile: Stop only, which the engine takes.
    #[test]
    fn harbinger_moves_nothing_when_the_discard_pile_is_empty() {
        let g = harbinger_played(&[]);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Treasure)));
        assert_eq!(g.size(Loc::Deck(P0)), 0);
    }

    /// Dominion2nd p.8, p.12: the card Harbinger draws is seen by P0 alone. The worlds swap a
    /// card in P0's hand with the one on top of its deck; P1 cannot tell them apart through
    /// P1's next decision.
    #[test]
    fn the_card_harbinger_draws_is_hidden_from_the_other_player() {
        alike(P1, drawing(&["Harbinger"], id::HARBINGER, 1), 1, playing(&[id::HARBINGER]));
    }
}
