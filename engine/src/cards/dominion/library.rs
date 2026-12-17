//! Draws one card at a time until the hand holds seven. A drawn Action may be put aside face up
//! instead of kept; the cards put aside go to the discard pile once drawing stops, and a reshuffle in
//! the middle does not take them in (Dominion2nd p.13). With seven or more in hand at the start,
//! nothing is drawn.
//!
//! `Skip` holds the drawn card, which only its owner has seen (p.13, p.9). Its `holds!` line
//! declares that, so the other player's observation hides the card (`observe.rs`).

use crate::card::prelude::*;

pub(crate) struct Library;

impl Behavior for Library {
    const ID: CardId = id::LIBRARY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Library>, me: Me) {
    h.plan().then(Next { owner: me.owner() });
}

/// Draws the next card, or ends when the hand is full.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Next {
    owner: Player,
}

impl Then<Library> for Next {
    fn resume(self, h: Hook<'_, Library>) {
        let full = h.hand_size(self.owner) >= 7;
        let mut p = h.plan();
        if full {
            p.discard_aside(self.owner);
        } else {
            p.draw(self.owner, 1).after(Drew { owner: self.owner });
        }
    }
}

/// Receives the card just drawn (B1, B10).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Drew {
    owner: Player,
}

impl After<Library> for Drew {
    fn resume(self, h: Hook<'_, Library>, did: Outcome) {
        let owner = self.owner;
        let action = did.card.filter(|&c| h.state().types_of(c, Whose::Player(owner)).has(Types::ACTION));
        let mut p = h.plan();
        match (did.card, action) {
            (None, _) => {
                p.discard_aside(owner);
            }
            (Some(_), Some(card)) => p.ask(Skip { owner, card }),
            (Some(_), None) => p.then(Next { owner }),
        }
    }
}

/// Picking the card puts it aside; Stop keeps it in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Skip {
    owner: Player,
    card: Slot,
}

impl Decide<Library> for Skip {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, _s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.card)
    }

    fn resume(self, h: Hook<'_, Library>, a: Option<Slot>) {
        let mut p = h.plan();
        if let Some(card) = a {
            p.set_aside(self.owner, card);
        }
        p.then(Next { owner: self.owner });
    }
}

frames!(Library => enum Frame {
    then Next(Next),
    after Drew(Drew),
    ask Skip(Skip),
});
holds!(Next { owner });
holds!(Drew { owner });
holds!(Skip { owner } drawn { card: owner, Types::ACTION });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn library_played(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Library", "Village", "Smithy"]);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g.play(id::LIBRARY);
        g
    }

    /// Dominion2nd p.13: a card at a time is drawn while the hand holds fewer than seven; no Action, no
    /// decision.
    #[test]
    fn library_draws_until_seven_cards_in_hand() {
        let g = library_played(&[id::LIBRARY, id::COPPER, id::COPPER], &[id::SILVER; 6], &[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (7, 1));
        assert!(g.past_actions());
    }

    /// Dominion2nd p.13: each Action drawn may be set aside instead, face up; the ones set aside
    /// are discarded once drawing stops. Stop keeps it.
    #[test]
    fn library_may_set_aside_each_action_and_discards_them_after() {
        let top = [id::VILLAGE, id::SILVER, id::SMITHY, id::GOLD];
        let mut g = library_played(&[id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[]);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::LIBRARY), 2)));
        assert_eq!(offered(&g.legal()), [None, Some("Village")]);
        for c in [card(id::COPPER), card(id::SMITHY), Choice::Mode(0)] {
            g.refused(c);
        }
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Aside(P0), id::VILLAGE), g.seen(P1, Loc::Aside(P0), id::VILLAGE)), (1, 1));
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")], "Silver drawn without a question");
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Hand(P0)), 7, "Smithy kept, then Gold");
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.size(Loc::Aside(P0))), (1, 0));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::GOLD), 0, "a kept card stays hidden");
    }

    /// Dominion2nd p.8, p.13: the cards Library draws are seen by P0 alone. The worlds swap each
    /// card drawn, at every position, with a card in P0's hand; P1 cannot tell them apart
    /// through P1's next decision.
    #[test]
    fn the_cards_library_draws_are_hidden_from_the_other_player() {
        let w = worlds(&["Library", "Village", "Smithy"], id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![y; 3];
            top.extend([id::COPPER; 16]);
            g.arrange(P0, &[id::LIBRARY, x, x, x, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::LIBRARY]));
    }

    /// Dominion2nd p.13: seven cards in hand at the start: nothing drawn.
    #[test]
    fn library_with_seven_cards_in_hand_draws_nothing() {
        let mut hand = vec![id::LIBRARY];
        hand.extend([id::COPPER; 7]);
        let g = library_played(&hand, &[id::GOLD], &[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (7, 1));
    }

    /// Dominion2nd p.13, p.8: the deck runs out part way; the discard pile is shuffled to go on,
    /// and the cards set aside are not shuffled in.
    #[test]
    fn library_does_not_shuffle_in_the_cards_set_aside() {
        let hand = [id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = library_played(&hand, &[id::VILLAGE, id::SILVER], &[id::GOLD, id::DUCHY]);
        g.step(card(id::VILLAGE));
        assert_eq!(g.size(Loc::Hand(P0)), 7, "Silver, then Gold and Duchy from the shuffle");
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::DUCHY)), (1, 1));
        assert_eq!(
            (g.count(Loc::Discard(P0), id::VILLAGE), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))),
            (1, 1, 0)
        );
    }

    /// Dominion2nd p.8: with the deck and the discard pile empty, drawing stops short of seven.
    #[test]
    fn library_stops_when_there_is_nothing_left_to_draw() {
        let g = library_played(&[id::LIBRARY], &[id::COPPER, id::COPPER], &[]);
        assert_eq!(g.size(Loc::Hand(P0)), 2);
    }

    /// Every card set aside: the deck runs out and the discard pile, shuffled, runs out too;
    /// every card set aside is discarded after.
    #[test]
    fn library_with_every_card_set_aside() {
        let mut g = library_played(&[id::LIBRARY], &[id::VILLAGE; 4], &[id::SMITHY, id::SMITHY]);
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::LIBRARY)) {
            let drawn = g.legal()[1];
            g.step(drawn);
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.size(Loc::Aside(P0))), (0, 0, 0));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.count(Loc::Discard(P0), id::SMITHY)), (4, 2));
        let (stack, _, _) = g.bounds(&["Library", "Village", "Smithy"]);
        assert!(g.max.stack <= stack, "{:?} against {stack}", g.max);
    }
}
