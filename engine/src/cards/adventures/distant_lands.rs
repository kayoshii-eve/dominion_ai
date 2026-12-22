//! Played: onto the Tavern mat, where it is never called. At game end it is worth four points on
//! its owner's mat and none anywhere else (Dominion-Adventures-Rules p.11).

use crate::card::prelude::*;

pub(crate) struct DistantLands;

impl Behavior for DistantLands {
    const ID: CardId = id::DISTANT_LANDS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
    const SCORES_ON_MAT: bool = true;
}

fn play(h: Hook<'_, DistantLands>, me: Me) {
    h.plan().to_tavern(me);
}

fn score(_s: &State, _p: Player) -> i16 {
    4
}

frames!(DistantLands => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Distant Lands", "Throne Room", "Overlord", "Possession", "Gardens"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    fn on_mat(g: &Game, p: Player) -> u8 {
        g.count(Loc::Tavern(p), id::DISTANT_LANDS)
    }

    /// Dominion-Adventures-Rules p.11: four points on the mat, none in hand. `arrange` leaves P0
    /// no other Victory card; P1 keeps its three Estates.
    #[test]
    fn scores_four_on_the_mat_and_nothing_elsewhere() {
        let mut g = ready(&[id::DISTANT_LANDS, id::DISTANT_LANDS]);
        assert_eq!(g.vp(), [0, 3]);
        g.play(id::DISTANT_LANDS);
        assert_eq!((on_mat(&g, P0), g.vp(), g.actions()), (1, [4, 3], 0));
    }

    /// Under Throne Room it moves once; Overlord plays the one in the pile, which cannot move.
    #[test]
    fn under_throne_room_and_overlord() {
        let mut g = ready(&[id::THRONE_ROOM, id::DISTANT_LANDS]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::DISTANT_LANDS));
        assert_eq!((on_mat(&g, P0), g.vp()[0]), (1, 4));

        let mut g = ready(&[id::OVERLORD]);
        g.play(id::OVERLORD);
        g.step(card(id::DISTANT_LANDS));
        assert_eq!((on_mat(&g, P0), g.count(Loc::Supply, id::DISTANT_LANDS), g.vp()[0]), (0, 8, 0));
    }

    /// In a possessed turn it goes to the possessed player's mat and scores for that player.
    #[test]
    fn under_possession_it_is_the_possessed_player_s() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::DISTANT_LANDS], &[id::COPPER; 10], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::DISTANT_LANDS);
        assert_eq!((on_mat(&g, P1), g.vp()), (1, [0, 4]));
    }

    /// Gardens counts it once, wherever it is.
    #[test]
    fn counts_once_among_its_owner_s_cards() {
        let mut g = ready(&[id::DISTANT_LANDS, id::GARDENS]);
        let coppers = [id::COPPER; 8];
        g.arrange(P0, &[id::DISTANT_LANDS, id::GARDENS], &coppers, &[], &[]);
        g.play(id::DISTANT_LANDS);
        assert_eq!((g.s.owned(P0), g.vp()[0]), (10, 5));
    }

    /// It has left play once resolved, so a Royal Carriage on the mat is offered no call
    /// (Dominion-Adventures-Rules p.14).
    #[test]
    fn a_royal_carriage_cannot_replay_it() {
        let mut g = Game::with_carriage("Distant Lands", &[id::DISTANT_LANDS, id::COPPER], &[]);
        g.play(id::DISTANT_LANDS);
        assert_eq!(g.asks().map(|a| (a.2, a.1)), Some((0, Asker::Turn(Phase::Treasure))));
        assert_eq!((on_mat(&g, P0), g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE)), (1, 1));
    }
}
