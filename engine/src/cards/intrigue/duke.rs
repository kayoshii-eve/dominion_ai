//! At game end, one point per Duchy its owner has, wherever it is, for each Duke.

use crate::card::prelude::*;

pub(crate) struct Duke;

impl Behavior for Duke {
    const ID: CardId = id::DUKE;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    s.slot_of(id::DUCHY).map_or(0, |duchy| s.owned_of(p, duchy) as i16)
}

frames!(Duke => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// A Duchy put on the Island mat still counts.
    #[test]
    fn a_duchy_on_a_mat_counts() {
        let mut g = Game::new(&["Duke", "Island"]);
        g.arrange(P0, &[id::DUKE, id::ISLAND, id::DUCHY], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::ISLAND);
        g.step(card(id::DUCHY));
        assert_eq!((g.count(Loc::IslandMat(P0), id::DUCHY), super::score(&g.s, P0)), (1, 1));
    }

    /// Each Duke is worth the Duchies in every zone.
    #[test]
    fn a_point_per_duchy_wherever_it_is() {
        let mut g = Game::new(&["Duke"]);
        g.arrange(P0, &[id::DUKE, id::DUCHY], &[id::DUCHY], &[id::COPPER], &[id::DUCHY]);
        assert_eq!(super::score(&g.s, P0), 3);
        assert_eq!(super::score(&g.s, P1), 0);
    }
}
