//! A Treasure worth two coins that is also worth two points (`docs/rules/cards/intrigue.md`).

use crate::card::prelude::*;

pub(crate) struct Harem;

impl Behavior for Harem {
    const ID: CardId = id::HAREM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn play(h: Hook<'_, Harem>, _me: Me) {
    h.plan().add_coins(2);
}

fn score(_s: &State, _p: Player) -> i16 {
    2
}

frames!(Harem => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// A Treasure in the Buy phase, two points at the end, and no Action to play.
    #[test]
    fn a_treasure_and_two_points() {
        let mut g = Game::new(&["Harem"]);
        g.arrange(P0, &[id::HAREM], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::HAREM);
        assert_eq!(g.coins(), 2);
        assert_eq!(super::score(&g.s, P0), 2);
    }
}
