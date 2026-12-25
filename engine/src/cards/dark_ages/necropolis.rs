//! Two Actions. A Shelter: each player starts with one in a game with Shelters, and it has no pile
//! (Dominion-Rules-DarkAges p.11).

use crate::card::prelude::*;

pub(crate) struct Necropolis;

impl Behavior for Necropolis {
    const ID: CardId = id::NECROPOLIS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Necropolis>, _me: Me) {
    h.plan().add_actions(2);
}

frames!(Necropolis => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    fn game(piles: &[&str], landscapes: &[&str], hand: &[CardId]) -> Game {
        let k = Kingdom::from_names(piles, landscapes).and_then(Kingdom::with_shelters).expect("runs");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Rules-DarkAges p.11: two Actions, and two more under Throne Room.
    #[test]
    fn it_gives_two_actions() {
        let mut g = game(&["Throne Room"], &[], &[id::NECROPOLIS]);
        g.play(id::NECROPOLIS);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::NECROPOLIS)), (2, 0, 1));
        let mut g = game(&["Throne Room"], &[], &[id::THRONE_ROOM, id::NECROPOLIS]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::NECROPOLIS));
        assert_eq!(g.actions(), 4);
    }

    /// The same page: a Shelter has no pile. A Way that sends its card back leaves it in play, and one
    /// that gains for the return is not offered it.
    #[test]
    fn it_has_no_pile_to_go_back_to() {
        let mut g = game(&["Village"], &["Way of the Horse"], &[id::NECROPOLIS]);
        g.play(id::NECROPOLIS);
        g.step(card(id::WAY_OF_THE_HORSE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 1));
        assert_eq!([Loc::InPlay(P0), Loc::Supply].map(|at| g.count(at, id::NECROPOLIS)), [1, 0]);

        let mut g = game(&["Village"], &["Way of the Butterfly"], &[id::NECROPOLIS, id::VILLAGE]);
        g.play(id::NECROPOLIS);
        g.step(card(id::WAY_OF_THE_BUTTERFLY));
        assert!(g.past_actions() || g.asks().is_some_and(|(_, by, _)| by == Asker::Turn(Phase::Action)));
        assert_eq!([Loc::InPlay(P0), Loc::Supply].map(|at| g.count(at, id::NECROPOLIS)), [1, 0]);
    }
}
