//! Two coins; one while Envious holds this turn (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Silver;

impl Behavior for Silver {
    const ID: CardId = id::SILVER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Silver>, _me: Me) {
    let coins = if h.state().turn_has(Flag::EnviousTreasure) { 1 } else { 2 };
    h.plan().add_coins(coins);
}

frames!(Silver => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Playing a Silver adds exactly 2 coins.
    #[test]
    fn silver_gives_two_coins() {
        let mut g = Game::new(&[]);
        g.arrange(P0, &[id::SILVER], &[], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::SILVER);
        assert_eq!(g.coins(), 2);
    }
}
