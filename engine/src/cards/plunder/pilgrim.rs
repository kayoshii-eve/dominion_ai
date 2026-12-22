use crate::card::prelude::*;

pub(crate) struct Pilgrim;

impl Behavior for Pilgrim {
    const ID: CardId = id::PILGRIM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Pilgrim>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 4);
    p.ask(PutBack { owner: me.owner() });
}

/// Required while the hand holds a card. The other player does not see which.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    owner: Player,
}

impl Decide<Pilgrim> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Pilgrim>, card: Slot) {
        h.plan().topdeck(self.owner, card);
    }
}

frames!(Pilgrim => enum Frame {
    ask PutBack(PutBack),
});
holds!(PutBack { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Pilgrim", "Throne Room", "Overlord", "Royal Carriage", "Possession"];
    const TOP: [CardId; 4] = [id::SILVER, id::GOLD, id::ESTATE, id::DUCHY];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// PL p.6: four cards, then one card of the hand, drawn now or not, onto the deck.
    #[test]
    fn draws_four_then_puts_one_back() {
        let mut g = ready(&[id::PILGRIM, id::PROVINCE], &TOP);
        g.play(id::PILGRIM);
        assert_eq!((g.size(Loc::Hand(P0)), g.asks()), (5, Some((P0, Asker::Card(id::PILGRIM), 0))));
        g.refused(Choice::Stop);
        g.step(card(id::PROVINCE));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (4, 1));
        assert_eq!(g.s.known_top(P0, 0), Some(g.slot(id::PROVINCE)));
        assert_eq!(g.known(P1, Loc::Deck(P0)), 0);
    }

    /// An empty deck and discard pile: nothing drawn, and an empty hand puts nothing back.
    #[test]
    fn with_nothing_to_draw_and_an_empty_hand_nothing_happens() {
        let mut g = ready(&[id::PILGRIM], &[]);
        g.play(id::PILGRIM);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (0, 0));
    }

    /// The draw shuffles the discard pile in the middle.
    #[test]
    fn a_short_deck_is_shuffled_in_the_middle_of_the_draw() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::PILGRIM], &[id::SILVER], &[], &[id::GOLD; 3]);
        g.action_phase();
        g.play(id::PILGRIM);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::SILVER)), (3, 1));
    }

    /// Twice under Throne Room, again by Royal Carriage, and once by Overlord in place.
    #[test]
    fn under_throne_room_carriage_and_overlord() {
        let mut g = ready(&[id::THRONE_ROOM, id::PILGRIM, id::PROVINCE], &[id::COPPER; 10]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::PILGRIM));
        g.step(card(id::PROVINCE));
        g.step(card(id::PROVINCE));
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::PILGRIM)), (7, 2));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::PILGRIM, id::PROVINCE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::PILGRIM);
        g.step(card(id::PROVINCE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::PROVINCE));
        assert_eq!(g.played(id::PILGRIM), 2);

        let mut g = ready(&[id::OVERLORD, id::PROVINCE], &[id::COPPER; 6]);
        g.play(id::OVERLORD);
        g.step(card(id::PILGRIM));
        g.step(card(id::PROVINCE));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::PILGRIM)), (4, 0));
    }

    /// In a possessed turn the possessor chooses the card, and it goes on the possessed
    /// player's deck.
    #[test]
    fn in_a_possessed_turn_the_possessor_chooses() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 12]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::PILGRIM, id::PROVINCE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::PILGRIM);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::PROVINCE));
        assert_eq!(g.s.known_top(P1, 0), Some(g.slot(id::PROVINCE)));
    }

    /// Which card went back is the owner's secret: two games differ only in the card put back,
    /// and the other player sees them alike.
    #[test]
    fn the_card_put_back_is_hidden_from_the_other_player() {
        let [a, b] = [id::PROVINCE, id::DUCHY].map(|c| {
            let mut g = ready(&[id::PILGRIM, id::PROVINCE, id::DUCHY], &[id::COPPER; 6]);
            g.play(id::PILGRIM);
            g.step(card(c));
            g
        });
        assert_ne!(a.s.known_top(P0, 0), b.s.known_top(P0, 0));
        assert!(a.s.observe(P1) == b.s.observe(P1));
    }
}
