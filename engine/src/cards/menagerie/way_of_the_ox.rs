//! A Way. Two Actions in place of the played card's own instructions
//! (Menagerie rulebook 2025 p.6, in the example of a turn).

use crate::card::prelude::*;

pub(crate) struct WayOfTheOx;

impl Behavior for WayOfTheOx {
    const ID: CardId = id::WAY_OF_THE_OX;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheOx>, _me: Me) {
    h.plan().add_actions(2);
}

frames!(WayOfTheOx => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_OX);

    /// A game with this Way alone; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Ox"], &[]);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    /// Two Actions and nothing of the Smithy; under Throne Room each play chooses for itself.
    #[test]
    fn gives_two_actions_and_each_play_of_a_throne_room_chooses() {
        let mut g = game(&["Smithy", "Throne Room"], &[id::THRONE_ROOM, id::SMITHY], &[id::COPPER; 5], &[]);
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::SMITHY));
        g.step(WAY);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 0));
        g.step(Choice::Stop);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.played(id::SMITHY)), (2, 3, 2));
    }

    /// Throne Room on a Caravan played twice by the Way: neither play followed its
    /// instructions, so both cards are discarded and no draw waits.
    #[test]
    fn a_duration_throne_room_plays_twice_by_the_way_does_not_stay() {
        let hand = [id::THRONE_ROOM, id::CARAVAN, id::COPPER];
        let mut g = game(&["Throne Room", "Caravan"], &hand, &[id::COPPER; 12], &[]);
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.play(id::CARAVAN);
        g.step(WAY);
        g.step(WAY);
        assert_eq!((g.actions(), g.pending()), (4, 0));
        g.next_turn();
        assert_eq!([id::THRONE_ROOM, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [0, 0]);
    }
}
