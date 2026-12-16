use crate::card::prelude::*;

pub(crate) struct Smithy;

impl Behavior for Smithy {
    const ID: CardId = id::SMITHY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Smithy>, me: Me) {
    h.plan().draw(me.owner(), 3);
}

frames!(Smithy => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion2nd p.14: three cards.
    #[test]
    fn smithy_draws_three_cards() {
        let mut g = Game::new(&["Smithy"]);
        g.arrange(P0, &[id::SMITHY], &[id::GOLD, id::SILVER, id::DUCHY, id::ESTATE], &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        for c in [id::GOLD, id::SILVER, id::DUCHY] {
            assert_eq!(g.count(Loc::Hand(P0), c), 1, "{}", c.name());
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.actions()), (3, 1, 0));
    }

    /// Dominion2nd p.7, p.8: a deck of one card is drawn, then the discard pile is shuffled under
    /// it and the rest come from there; with both short, as many as there are.
    #[test]
    fn smithy_shuffles_when_the_deck_runs_short_and_draws_what_there_is() {
        let mut g = Game::new(&["Smithy"]);
        g.arrange(P0, &[id::SMITHY], &[id::GOLD], &[], &[id::COPPER]);
        g.action_phase();
        g.play(id::SMITHY);
        assert_eq!(g.size(Loc::Hand(P0)), 2, "the Gold, then the Copper shuffled in");
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::COPPER)), (1, 1));
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (0, 0));
    }

    /// Dominion2nd p.8, p.14: the cards Smithy draws are seen by P0 alone. The worlds swap each
    /// card drawn, at every position, with a card in P0's hand; P1 cannot tell them apart
    /// through P1's next decision.
    #[test]
    fn the_cards_smithy_draws_are_hidden_from_the_other_player() {
        alike(P1, drawing(&["Smithy"], id::SMITHY, 3), 1, playing(&[id::SMITHY]));
    }
}
