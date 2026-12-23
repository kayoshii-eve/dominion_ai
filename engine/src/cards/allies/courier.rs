//! One coin; the top card of the deck is discarded; then the discard pile is looked through, and an
//! Action or a Treasure from it may be played. That play uses no Action, and Courier does not stay
//! in play for it.

use crate::card::prelude::*;

pub(crate) struct Courier;

impl Behavior for Courier {
    const ID: CardId = id::COURIER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Courier {}

fn play(h: Hook<'_, Courier>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.add_coins(1);
    p.discard_from_deck(owner, 0);
    p.look_discard(owner);
    p.ask(PlayOne { owner });
}

/// Stop plays nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayOne {
    owner: Player,
}

impl Decide<Courier> for PlayOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION.with(Types::TREASURE)))
    }

    fn resume(self, h: Hook<'_, Courier>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.owner, card, Loc::Discard(self.owner), None, 1);
        }
    }
}

frames!(Courier => enum Frame {
    ask PlayOne(PlayOne),
});
holds!(PlayOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 7] = ["Courier", "Throne Room", "Overlord", "Band of Misfits", "Village", "Smithy", "Caravan"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// A coin, the top card discarded, and any Action or Treasure of the pile offered.
    #[test]
    fn discards_the_top_and_plays_from_the_pile() {
        let mut g = ready(&[id::COURIER], &[id::GOLD, id::COPPER], &[id::VILLAGE, id::ESTATE]);
        g.play(id::COURIER);
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::GOLD)), (1, 1));
        assert_eq!(offered(&g.legal()), [None, Some("Gold"), Some("Village")]);
        g.refused(card(id::ESTATE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.count(Loc::InPlay(P0), id::VILLAGE)), (2, 1));
        assert_eq!(g.count(Loc::Hand(P0), id::COPPER), 1);
    }

    /// A Treasure is played for its coins, and Stop plays nothing.
    #[test]
    fn a_treasure_or_nothing() {
        let mut g = ready(&[id::COURIER], &[id::GOLD], &[]);
        g.play(id::COURIER);
        g.step(card(id::GOLD));
        assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::GOLD), g.actions()), (4, 1, 0));
        let mut g = ready(&[id::COURIER], &[id::GOLD], &[]);
        g.play(id::COURIER);
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.size(Loc::Discard(P0))), (1, 1));
    }

    /// With no card in deck or discard pile there is nothing to do.
    #[test]
    fn with_no_cards() {
        let g = ready(&[id::COURIER], &[], &[]);
        let mut g = g;
        g.play(id::COURIER);
        assert!(g.asks().is_none_or(|(_, a, _)| a != Asker::Card(id::COURIER)));
    }

    /// A Duration played from the pile stays by its own rule; Courier leaves.
    #[test]
    fn a_duration_stays_and_courier_does_not() {
        let mut g = ready(&[id::COURIER], &[id::CARAVAN, id::COPPER, id::COPPER], &[]);
        g.play(id::COURIER);
        g.step(card(id::CARAVAN));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::CARAVAN), 1);
        assert_eq!(g.count(Loc::InPlay(P0), id::COURIER), 0);
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::COURIER], &[id::VILLAGE, id::SMITHY], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::COURIER));
        g.step(Choice::Stop);
        g.step(card(id::SMITHY));
        assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::SMITHY)), (2, 1));
        for host in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[host], &[id::VILLAGE], &[]);
            g.play(host);
            g.step(card(id::COURIER));
            g.step(card(id::VILLAGE));
            assert_eq!((g.coins(), g.actions()), (1, 2), "{}", host.name());
        }
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Courier", "Possession", "Village"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::COURIER], &[id::VILLAGE, id::GOLD], &[], &[id::SILVER, id::ESTATE]);
        g.hide_discard(P1);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::COURIER);
        // The possessor looks through the pile with the player: all three cards of it.
        assert_eq!((g.actor(), g.known(P0, Loc::Discard(P1))), (Some(P0), 3));
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::InPlay(P1), id::VILLAGE), 1);
    }

    /// The pile looked through is P0's: the other player learns nothing of the cards below the
    /// top that P0 had not shown.
    #[test]
    fn the_cards_below_the_top_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::COURIER, x], &[id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::COURIER]));
    }

    /// The other player knows only the top of the pile: the card under it stays unknown, whether
    /// Courier plays a card from the pile or none.
    #[test]
    fn a_card_of_the_pile_never_shown_stays_hidden() {
        for pick in [None, Some(id::VILLAGE)] {
            let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
                g.arrange(P0, &[id::COURIER, y], &[id::COPPER, id::ESTATE], &[], &[id::VILLAGE, x, id::ESTATE]);
                g.hide_discard(P0);
                g.action_phase();
            });
            let mut play = playing(&[id::COURIER]);
            alike(P1, w, 0, |g| match g.asks() {
                Some((_, Asker::Card(id::COURIER), _)) => pick.map_or(Choice::Stop, card),
                _ => play(g),
            });
        }
    }
}
