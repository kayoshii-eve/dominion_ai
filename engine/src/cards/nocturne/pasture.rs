//! Shepherd's Heirloom: a coin, and at game end a point for each Estate its owner has
//! (Dominion-Nocturne-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct Pasture;

impl Behavior for Pasture {
    const ID: CardId = id::PASTURE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn play(h: Hook<'_, Pasture>, _me: Me) {
    h.plan().add_coins(1);
}

fn score(s: &State, p: Player) -> i16 {
    s.slot_of(id::ESTATE).map_or(0, |estate| s.owned_of(p, estate) as i16)
}

frames!(Pasture => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion-Nocturne-Rules p.9: a coin; a point for each Estate, for each Pasture.
    #[test]
    fn a_coin_and_a_point_for_each_estate() {
        let mut g = Game::new(&["Shepherd"]);
        g.arrange(P0, &[id::PASTURE], &[id::ESTATE, id::ESTATE, id::ESTATE], &[], &[]);
        g.arrange(P1, &[id::ESTATE], &[id::COPPER; 4], &[], &[]);
        assert_eq!(g.vp(), [3 + 3, 1]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::PASTURE);
        assert_eq!(g.coins(), 1);
    }
}
