use crate::card::prelude::*;

pub(crate) struct Village;

impl Behavior for Village {
    const ID: CardId = id::VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Village>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
}

frames!(Village => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion2nd p.14: one card and two more Actions; playing it used one, so two are left.
    #[test]
    fn village_draws_one_card_and_gives_two_actions() {
        let mut g = Game::new(&["Village", "Smithy"]);
        g.arrange(P0, &[id::VILLAGE, id::SMITHY], &[id::GOLD, id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!(g.actions(), 2);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0))), (1, 2), "the top card");
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")], "an Action is left to play");
    }

    /// Dominion2nd p.8: with no card in the deck or the discard pile nothing is drawn, and the
    /// Actions still come.
    #[test]
    fn village_with_nothing_to_draw_still_gives_the_actions() {
        let mut g = Game::new(&["Village", "Smithy"]);
        g.arrange(P0, &[id::VILLAGE, id::SMITHY], &[], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 1));
    }

    /// Dominion2nd p.8: the card drawn is seen by its owner only.
    #[test]
    fn the_card_village_draws_is_hidden_from_the_other_player() {
        let mut g = Game::new(&["Village"]);
        g.arrange(P0, &[id::VILLAGE], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!((g.seen(P0, Loc::Hand(P0), id::GOLD), g.seen(P1, Loc::Hand(P0), id::GOLD)), (1, 0));
    }
}
