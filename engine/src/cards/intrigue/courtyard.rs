//! Three cards, then one card of the hand goes on top of the deck.

use crate::card::prelude::*;

pub(crate) struct Courtyard;

impl Behavior for Courtyard {
    const ID: CardId = id::COURTYARD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Courtyard>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.ask(PutBack { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    owner: Player,
}

impl Decide<Courtyard> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Courtyard>, card: Slot) {
        h.plan().topdeck(self.owner, card);
    }
}

frames!(Courtyard => enum Frame {
    ask PutBack(PutBack),
});
holds!(PutBack { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// The card put back is the next one drawn, and only its owner knows which.
    #[test]
    fn draws_three_and_puts_one_on_top() {
        let mut g = Game::new(&["Courtyard"]);
        g.arrange(P0, &[id::COURTYARD, id::GOLD], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::COURTYARD);
        g.step(card(id::GOLD));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (3, 4));
        assert_eq!(g.seen(P0, Loc::Deck(P0), id::GOLD), 1);
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::GOLD), 0);
    }

    /// An empty deck takes no shuffle: the card put back is the whole deck.
    #[test]
    fn with_nothing_to_draw() {
        let mut g = Game::new(&["Courtyard"]);
        g.arrange(P0, &[id::COURTYARD, id::GOLD], &[], &[], &[]);
        g.action_phase();
        g.play(id::COURTYARD);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (0, 1));
    }

    /// Two worlds that differ only in the card put back look the same to the other player.
    #[test]
    fn the_other_player_cannot_tell_which_card_went_back() {
        let world = |back: CardId| {
            let mut g = Game::new(&["Courtyard"]);
            g.ask_everything();
            g.arrange(P0, &[id::COURTYARD, id::GOLD, id::SILVER], &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            g.play(id::COURTYARD);
            g.step(card(back));
            g.s.observe(P1)
        };
        assert!(world(id::GOLD) == world(id::SILVER));
    }

    /// The draw shuffles in the middle; the card put back lies on what is left.
    #[test]
    fn with_a_shuffle_in_the_middle_of_the_draw() {
        let mut g = Game::new(&["Courtyard"]);
        g.ask_everything();
        g.arrange(P0, &[id::COURTYARD], &[id::GOLD], &[], &[id::SILVER, id::SILVER, id::SILVER]);
        g.action_phase();
        g.play(id::COURTYARD);
        g.step(card(id::GOLD));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.seen(P0, Loc::Deck(P0), id::GOLD)), (2, 2, 1));
    }
}
