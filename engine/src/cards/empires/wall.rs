//! A Landmark. At game end, each player loses a point for each card they have after the first 15
//! (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct Wall;

impl Behavior for Wall {
    const ID: CardId = id::WALL;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    -(s.owned(p).saturating_sub(15) as i16)
}

frames!(Wall => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// A point less for each card after the first fifteen.
    #[test]
    fn a_point_less_for_each_card_after_fifteen() {
        for (cards, points) in [(0, 0), (15, 0), (16, -1), (25, -10)] {
            let mut g = Game::traits(&["Village"], &["Wall"], &[]);
            g.arrange(P0, &[], &[], &vec![id::COPPER; cards], &[]);
            assert_eq!(g.landmark_vp()[0], points, "{cards} cards");
        }
    }

    /// Hand, deck, discard pile, play, the three mats of cards and the card Haven set aside.
    #[test]
    fn every_zone_counts() {
        let piles = ["Island", "Native Village", "Haven", "Royal Carriage", "Village"];
        let mut g = Game::traits(&piles, &["Wall"], &[]);
        let hand = [id::ISLAND, id::ESTATE, id::HAVEN, id::NATIVE_VILLAGE, id::VILLAGE];
        g.arrange(P0, &hand, &[id::COPPER; 6], &[id::COPPER; 4], &[id::COPPER; 3]);
        g.action_phase();
        let before = g.landmark_vp()[0];
        assert_eq!(before, -3, "eighteen cards");
        g.play(id::VILLAGE);
        g.play(id::ISLAND);
        g.step(card(id::ESTATE));
        g.play(id::NATIVE_VILLAGE);
        g.step(Choice::Mode(0));
        g.play(id::HAVEN);
        g.step(card(id::COPPER));
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        let mats = [Loc::IslandMat(P0), Loc::VillageMat(P0), Loc::Tavern(P0)].map(|at| g.size(at));
        assert_eq!((mats, g.size(Loc::Waiting(Group::haven(P0)))), ([2, 1, 1], 1));
        assert_eq!(g.landmark_vp()[0], before - 1, "the Carriage is one card more");
    }

    /// Cards a possessed turn set aside are still their owner's.
    #[test]
    fn a_card_that_waits_under_possession_counts() {
        let mut g = Game::traits(&["Possession", "Chapel", "Village"], &["Wall"], &[]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::CHAPEL, id::VILLAGE], &[id::COPPER; 16], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.ask_everything();
        let before = g.landmark_vp()[1];
        g.play(id::CHAPEL);
        g.step(card(id::VILLAGE));
        g.step(Choice::Stop);
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::VILLAGE), 1);
        assert_eq!(g.landmark_vp()[1], before);
    }

    /// Scores go below 0, the higher one wins, and a tie goes to the player with fewer turns
    /// (Dominion2nd p.6). Wolf Den beside it adds up.
    #[test]
    fn the_result_holds_negative_scores_and_the_tie_rule() {
        let end = |mine: usize, theirs: usize| {
            let mut g = Game::traits(&["Village"], &["Wall", "Wolf Den"], &[]);
            g.drain(id::PROVINCE, 8);
            g.arrange(P0, &[], &[], &vec![id::COPPER; mine], &[]);
            g.arrange(P1, &[], &[], &vec![id::COPPER; theirs], &[]);
            g.action_phase();
            g.until(P0, Phase::Buy);
            g.step(Choice::Stop);
            let result = g.s.status().over().expect("no Province is left");
            (result.vp, result.winner)
        };
        assert_eq!(end(20, 25), ([-5, -10], Some(P0)));
        assert_eq!(end(25, 20), ([-10, -5], Some(P1)));
        assert_eq!(end(20, 20), ([-5, -5], Some(P1)), "P0 has had the one turn");
        let mut g = Game::traits(&["Village"], &["Wall", "Wolf Den"], &[]);
        g.arrange(P0, &[id::ESTATE], &[], &[id::COPPER; 15], &[]);
        assert_eq!(g.landmark_vp()[0], -1 - 3);
    }
}
