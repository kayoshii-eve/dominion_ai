//! One card and one more Action. Then the top deck card is shown to both players; it goes to
//! the hand when it costs two coins or less, and otherwise stays where it is. A cost that
//! includes a Potion or Debt never counts as that cheap (Dominion-Nocturne-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct WillOWisp;

impl Behavior for WillOWisp {
    const ID: CardId = id::WILL_O_WISP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, WillOWisp>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(1);
    p.reveal_in_place(owner, 1).after(Shown { owner });
}

/// Receives the shown card; nothing when deck and discard pile were both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<WillOWisp> for Shown {
    fn resume(self, h: Hook<'_, WillOWisp>, did: Outcome) {
        let cheap = did.card.is_some_and(|c| h.state().cost_of(c).le(Cost::coins(2)));
        if cheap {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(WillOWisp => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const REST: [CardId; 3] = [id::ESTATE; 3];

    /// P0 holds `hand`, then three Estates; its deck is `top`.
    fn at(mut g: Game, hand: &[CardId], top: &[CardId]) -> Game {
        g.arrange(P0, &[hand, &REST].concat(), top, &[], &[]);
        g.action_phase();
        g
    }

    /// The Copper is drawn, then `shown` is turned up. Returns whether it reached the hand, and
    /// checks that both players know it where it is, and that only its owner knows the Copper.
    fn turned_up(mut g: Game, shown: CardId) -> bool {
        g = at(g, &[id::WILL_O_WISP], &[id::COPPER, shown, id::GOLD]);
        g.play(id::WILL_O_WISP);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::COPPER)), (1, 1 + u8::from(shown == id::COPPER)));
        let taken = g.size(Loc::Hand(P0)) == 3 + 2;
        let at = if taken { Loc::Hand(P0) } else { Loc::Deck(P0) };
        assert_eq!((g.seen(P1, at, shown), g.known(P1, at)), (1, 1), "{}", shown.name());
        assert_eq!(g.size(Loc::Deck(P0)), 1 + u16::from(!taken));
        taken
    }

    /// Dominion-Nocturne-Rules p.9: the card and the Action, then the next card shown to both. One
    /// of at most two coins goes to the hand; one of more stays on top, known to both, and so does
    /// one with Debt in its cost and fewer coins (Overlord: 8 Debt). The cost is the one it has
    /// now: Cheap makes a Village cost 2.
    #[test]
    fn the_card_turned_up_goes_to_the_hand_up_to_two_coins() {
        let piles = ["Druid", "Village", "Overlord", "Cellar"];
        for (shown, taken) in [
            (id::COPPER, true),
            (id::WILL_O_WISP, true),
            (id::ESTATE, true),
            (id::CELLAR, true),
            (id::VILLAGE, false),
            (id::SILVER, false),
            (id::OVERLORD, false),
        ] {
            assert_eq!(turned_up(Game::new(&piles), shown), taken, "{}", shown.name());
        }
        assert!(turned_up(Game::traits(&piles, &[], &[("Cheap", "Village")]), id::VILLAGE));
        assert!(!turned_up(Game::traits(&piles, &[], &[("Cheap", "Overlord")]), id::OVERLORD));
    }

    /// With the deck empty after the draw the discard pile is shuffled for the reveal; with no
    /// card anywhere nothing is shown.
    #[test]
    fn it_shuffles_for_the_reveal_and_does_nothing_with_no_card_left() {
        for (discard, in_hand) in [(&[id::ESTATE][..], 5), (&[], 4)] {
            let mut g = Game::new(&["Druid"]);
            g.arrange(P0, &[id::WILL_O_WISP, id::ESTATE, id::ESTATE, id::ESTATE], &[id::COPPER], &[], discard);
            g.action_phase();
            g.play(id::WILL_O_WISP);
            assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.actions()), (in_hand, 0, 1));
        }
    }

    /// An Action card like another for the cards that play one from a hand, a deck or play:
    /// Throne Room, Vassal, Royal Carriage, and Way of the Mouse in place of its instructions.
    #[test]
    fn cards_that_play_an_action_card_play_it() {
        let coppers = [id::COPPER; 12];
        let mut g = at(Game::new(&["Druid", "Throne Room"]), &[id::THRONE_ROOM, id::WILL_O_WISP], &coppers);
        g.play(id::THRONE_ROOM);
        g.step(card(id::WILL_O_WISP));
        assert_eq!((g.played(id::WILL_O_WISP), g.actions(), g.size(Loc::Hand(P0))), (2, 2, 3 + 4));

        let top = [&[id::WILL_O_WISP][..], &coppers].concat();
        let mut g = at(Game::new(&["Druid", "Vassal"]), &[id::VASSAL], &top);
        g.play(id::VASSAL);
        g.step(card(id::WILL_O_WISP));
        assert_eq!((g.played(id::WILL_O_WISP), g.size(Loc::Hand(P0))), (1, 3 + 2));

        let mut g = Game::new(&["Druid", "Royal Carriage"]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        let mut g = at(g, &[id::WILL_O_WISP], &coppers);
        g.play(id::WILL_O_WISP);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.played(id::WILL_O_WISP), g.actions(), g.size(Loc::Hand(P0))), (2, 2, 3 + 4));

        let g = Game::mouse(&["Druid"], "Village", Rules::default(), 17);
        let mut g = at(g, &[id::WILL_O_WISP], &coppers);
        g.play(id::WILL_O_WISP);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.played(id::VILLAGE), g.actions(), g.size(Loc::Hand(P0))), (1, 2, 3 + 1));
    }
}
