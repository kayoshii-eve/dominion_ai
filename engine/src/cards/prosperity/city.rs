//! One card and two Actions; with one empty Supply pile another card, with two also a Buy and a
//! coin (Prosperity-2022 p.4). The piles are counted when it is played.

use crate::card::prelude::*;

pub(crate) struct City;

impl Behavior for City {
    const ID: CardId = id::CITY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The steps are the same whatever the count, with nothing in those the piles do not give.
fn play(h: Hook<'_, City>, me: Me) {
    let empty = h.state().empty_supply_piles();
    let (owner, two) = (me.owner(), u8::from(empty >= 2));
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(2);
    p.draw(owner, u8::from(empty >= 1));
    p.add_buys(two);
    p.add_coins(two);
}

frames!(City => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["City", "Village", "Smithy", "Throne Room", "Overlord", "Possession"];

    fn ready(hand: &[CardId], empty: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        for &c in empty {
            g.drain(c, 10);
        }
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    fn got(g: &Game) -> (u16, u8, u8, u16) {
        (g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.coins())
    }

    /// Prosperity-2022 p.4: by the number of empty Supply piles, three no more than two.
    #[test]
    fn grows_with_the_empty_supply_piles() {
        let cases: [(&[CardId], (u16, u8, u8, u16)); 4] = [
            (&[], (1, 2, 1, 0)),
            (&[id::VILLAGE], (2, 2, 1, 0)),
            (&[id::VILLAGE, id::SMITHY], (2, 2, 2, 1)),
            (&[id::VILLAGE, id::SMITHY, id::OVERLORD], (2, 2, 2, 1)),
        ];
        for (empty, want) in cases {
            let mut g = ready(&[id::CITY], empty, &[id::COPPER; 5], &[]);
            g.play(id::CITY);
            assert_eq!(got(&g), want, "{empty:?}");
        }
    }

    /// Each play counts again; the second card shuffles in the middle; Overlord plays it.
    #[test]
    fn under_throne_room_and_overlord_with_a_short_deck() {
        let mut g = ready(&[id::THRONE_ROOM, id::CITY], &[id::VILLAGE], &[id::COPPER], &[id::ESTATE; 3]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CITY));
        assert_eq!(got(&g), (4, 4, 1, 0));
        let mut g = ready(&[id::OVERLORD], &[id::VILLAGE, id::SMITHY], &[id::COPPER; 3], &[]);
        g.play(id::OVERLORD);
        g.step(card(id::CITY));
        assert_eq!(got(&g), (2, 2, 2, 1));
    }

    /// In a possessed turn the possessed player has what it gives.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.drain(id::VILLAGE, 10);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::CITY], &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::CITY);
        assert_eq!((g.count(Loc::Hand(P1), id::SILVER), g.actions()), (2, 2));
    }
}
