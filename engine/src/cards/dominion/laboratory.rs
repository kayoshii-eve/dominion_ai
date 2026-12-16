use crate::card::prelude::*;

pub(crate) struct Laboratory;

impl Behavior for Laboratory {
    const ID: CardId = id::LABORATORY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Laboratory>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(1);
}

frames!(Laboratory => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion2nd p.13: two cards and one more Action.
    #[test]
    fn laboratory_draws_two_and_gives_an_action() {
        let mut g = Game::new(&["Laboratory"]);
        g.arrange(P0, &[id::LABORATORY, id::LABORATORY], &[id::GOLD, id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::LABORATORY);
        assert_eq!(g.actions(), 1);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::SILVER)), (1, 1));
        assert_eq!(offered(&g.legal()), [None, Some("Laboratory")]);
    }

    /// Dominion2nd p.8: one card left and an empty discard pile: one card drawn.
    #[test]
    fn laboratory_draws_what_is_left() {
        let mut g = Game::new(&["Laboratory"]);
        g.arrange(P0, &[id::LABORATORY], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::LABORATORY);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1));
    }

    /// Dominion2nd p.8, p.13: the cards Laboratory draws are seen by P0 alone. The worlds swap each
    /// card drawn, at every position, with a card in P0's hand; P1 cannot tell them apart
    /// through P1's next decision.
    #[test]
    fn the_cards_laboratory_draws_are_hidden_from_the_other_player() {
        alike(P1, drawing(&["Laboratory"], id::LABORATORY, 2), 1, playing(&[id::LABORATORY]));
    }
}
