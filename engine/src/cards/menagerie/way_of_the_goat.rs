//! A Way. One card of the hand is trashed, never the played card (the saved Japanese wiki page on
//! the expansion). With an empty hand nothing is asked.

use crate::card::prelude::*;

pub(crate) struct WayOfTheGoat;

impl Behavior for WayOfTheGoat {
    const ID: CardId = id::WAY_OF_THE_GOAT;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheGoat>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<WayOfTheGoat> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, WayOfTheGoat>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(WayOfTheGoat => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_GOAT);

    /// A game with this Way alone; P0 holds `hand`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Goat"], &[]);
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g
    }

    /// The card trashed is one of the hand, a second copy of the played card too; the played card
    /// stays. One must go.
    #[test]
    fn trashes_a_card_of_the_hand_and_never_the_played_card() {
        let mut g = game(&["Smithy"], &[id::SMITHY, id::SMITHY, id::ESTATE]);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!(g.legal(), vec![card(id::ESTATE), card(id::SMITHY)]);
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::InPlay(P0), id::SMITHY), g.count(Loc::Trash, id::SMITHY)), (1, 1));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 0));
    }

    #[test]
    fn with_an_empty_hand_it_asks_nothing_and_the_card_does_nothing() {
        let mut g = game(&["Smithy"], &[id::SMITHY]);
        let trashed = g.size(Loc::Trash);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Hand(P0)), g.past_actions()), (trashed, 0, true));
    }

    /// The trash opens its window: Rats draws a card when trashed.
    #[test]
    fn the_trashed_card_s_own_ability_works() {
        let mut g = game(&["Smithy", "Rats"], &[id::SMITHY, id::RATS]);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.count(Loc::Trash, id::RATS), g.count(Loc::Hand(P0), id::COPPER)), (1, 1));
    }

    /// The trashed card is shown, the rest of the hand is not: the worlds swap a card kept in
    /// hand with one in the deck.
    #[test]
    fn the_other_player_sees_the_card_trashed_and_nothing_kept() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = Game::traits(&["Smithy"], &["Way of the Goat"], &[]);
            g.arrange(P0, &[id::SMITHY, id::ESTATE, x], &[y, id::COPPER], &[], &[]);
            g.action_phase();
            g.play(id::SMITHY);
            g.step(WAY);
            g
        });
        assert!(a.s.observe(P1) == b.s.observe(P1));
        let trashed = a.count(Loc::Trash, id::ESTATE);
        a.step(card(id::ESTATE));
        b.step(card(id::ESTATE));
        assert_eq!(a.count(Loc::Trash, id::ESTATE), trashed + 1);
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "the other player told them apart");
    }
}
