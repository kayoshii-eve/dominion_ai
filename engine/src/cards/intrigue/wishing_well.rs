//! A card and an Action; a card is named, then the top card of the deck is revealed and goes
//! to the hand if it is the card named. The choices are every card of the game.

use crate::card::prelude::*;

pub(crate) struct WishingWell;

impl Behavior for WishingWell {
    const ID: CardId = id::WISHING_WELL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, WishingWell>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(Name { owner: me.owner() });
}

/// Both players hear the name (`view::shows_choice`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Name {
    owner: Player,
}

impl Decide<WishingWell> for Name {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::kinds()
    }

    fn resume(self, h: Hook<'_, WishingWell>, name: Slot) {
        h.plan().reveal_in_place(self.owner, 1).after(Shown { owner: self.owner, name });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
    name: Slot,
}

impl After<WishingWell> for Shown {
    fn resume(self, h: Hook<'_, WishingWell>, did: Outcome) {
        if did.card == Some(self.name) && did.moved > 0 {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(WishingWell => enum Frame {
    ask Name(Name),
    after Shown(Shown),
});
holds!(Name { owner });
holds!(Shown { owner } cards { name });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn named(c: CardId) -> Game {
        let mut g = Game::new(&["Wishing Well"]);
        g.arrange(P0, &[id::WISHING_WELL], &[id::COPPER, id::GOLD, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::WISHING_WELL);
        g.step(card(c));
        g
    }

    /// The right name takes the card; a wrong one leaves it on top, seen by both.
    #[test]
    fn the_right_name_takes_the_card() {
        let g = named(id::GOLD);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Deck(P0))), (1, 1, 1));
        let g = named(id::PROVINCE);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Deck(P0))), (0, 2));
        assert_eq!((g.seen(P0, Loc::Deck(P0), id::GOLD), g.seen(P1, Loc::Deck(P0), id::GOLD)), (1, 1));
    }

    /// The reveal shuffles when the draw took the last card.
    #[test]
    fn the_reveal_shuffles_the_discard_pile() {
        let mut g = Game::new(&["Wishing Well"]);
        g.ask_everything();
        g.arrange(P0, &[id::WISHING_WELL], &[id::COPPER], &[], &[id::GOLD]);
        g.action_phase();
        g.play(id::WISHING_WELL);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Deck(P0))), (1, 0));
    }
}
