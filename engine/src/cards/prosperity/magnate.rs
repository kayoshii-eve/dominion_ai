//! Reveal the hand; one card for each Treasure in it (Prosperity-2022 p.6). The Treasures are
//! counted as revealed, so those drawn count for nothing.

use crate::card::prelude::*;

pub(crate) struct Magnate;

impl Behavior for Magnate {
    const ID: CardId = id::MAGNATE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Magnate>, me: Me) {
    let owner = me.owner();
    let treasures = h.state().count_of(Loc::Hand(owner), Types::TREASURE);
    let mut p = h.plan();
    p.reveal_hand(owner);
    p.draw(owner, treasures.min(u8::MAX.into()) as u8);
}

frames!(Magnate => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Magnate", "Throne Room", "Royal Carriage", "Overlord", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Prosperity-2022 p.6: a card for each Treasure held, the other player seeing the hand; a
    /// drawn Treasure does not add to it.
    #[test]
    fn draws_a_card_for_each_treasure_it_reveals() {
        let mut g = ready(&[id::MAGNATE, id::COPPER, id::SILVER, id::ESTATE], &[id::GOLD; 5], &[]);
        g.play(id::MAGNATE);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0))), (2, 5));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::ESTATE), 1);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::GOLD), 0, "the draw is private");
    }

    /// With no Treasure it draws nothing; the draw shuffles in the middle and stops when the
    /// cards run out.
    #[test]
    fn with_no_treasure_and_with_a_short_deck() {
        let mut g = ready(&[id::MAGNATE, id::ESTATE], &[id::GOLD], &[]);
        g.play(id::MAGNATE);
        assert_eq!(g.size(Loc::Hand(P0)), 1);
        let mut g = ready(&[id::MAGNATE, id::COPPER, id::COPPER, id::COPPER], &[id::ESTATE], &[id::DUCHY]);
        g.play(id::MAGNATE);
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.count(Loc::Hand(P0), id::DUCHY)), (1, 1));
    }

    /// Twice under Throne Room and Royal Carriage, and once from the Supply under Overlord.
    #[test]
    fn under_throne_room_royal_carriage_and_overlord() {
        let mut g = ready(&[id::THRONE_ROOM, id::MAGNATE, id::COPPER], &[id::ESTATE; 6], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MAGNATE));
        assert_eq!(g.size(Loc::Hand(P0)), 3);
        let mut g = ready(&[id::MAGNATE, id::COPPER], &[id::ESTATE; 6], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::MAGNATE);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.size(Loc::Hand(P0)), 3);
        let mut g = ready(&[id::OVERLORD, id::COPPER], &[id::ESTATE; 6], &[]);
        g.play(id::OVERLORD);
        g.step(card(id::MAGNATE));
        assert_eq!(g.size(Loc::Hand(P0)), 2);
    }

    /// In a possessed turn the possessed player draws.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::MAGNATE, id::COPPER], &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::MAGNATE);
        assert_eq!(g.count(Loc::Hand(P1), id::SILVER), 1);
    }
}
