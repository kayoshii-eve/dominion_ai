//! A coin. Worth one point for each Castle its owner has, itself included
//! (Dominion-Empires-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct HumbleCastle;

impl Behavior for HumbleCastle {
    const ID: CardId = id::HUMBLE_CASTLE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn play(h: Hook<'_, HumbleCastle>, _me: Me) {
    h.plan().add_coins(1);
}

fn score(s: &State, p: Player) -> i16 {
    s.owned_printed(p, Types::CASTLE) as i16
}

frames!(HumbleCastle => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const ALL: [CardId; 8] = [
        id::HUMBLE_CASTLE,
        id::CRUMBLING_CASTLE,
        id::SMALL_CASTLE,
        id::HAUNTED_CASTLE,
        id::OPULENT_CASTLE,
        id::SPRAWLING_CASTLE,
        id::GRAND_CASTLE,
        id::KINGS_CASTLE,
    ];

    /// Empires p.5: with two players one of each, the cheapest on top. The pile is no Action or
    /// Treasure pile, so it takes no Trait.
    #[test]
    fn eight_castles_lie_from_the_cheapest_down() {
        let g = Game::new(&["Humble Castle"]);
        assert_eq!(g.s.observe(P1).pile(id::GRAND_CASTLE), ALL);
        let k = Kingdom::from_names(&["Humble Castle"], &[]).expect("a kingdom");
        assert!(k.with_trait("Cheap", "Humble Castle").is_err());
    }

    #[test]
    fn a_coin_when_played() {
        let mut g = Game::new(&["Humble Castle"]);
        g.arrange(P0, &[id::HUMBLE_CASTLE], &[], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::HUMBLE_CASTLE);
        assert_eq!(g.coins(), 1);
    }

    /// Empires p.5: with all eight, Humble is worth 8, King's 16, and the others 1, 2, 2, 3, 4 and 5.
    /// Alone, Humble is worth 1.
    #[test]
    fn what_the_castles_are_worth() {
        for (hand, points) in [(&ALL[..], 8 + 17 + 16), (&ALL[..1], 1), (&ALL[6..], 5 + 4), (&ALL[1..6], 12)] {
            let mut g = Game::new(&["Humble Castle"]);
            g.arrange(P0, hand, &[], &[], &[]);
            assert_eq!(g.vp()[0], points, "{hand:?}");
        }
    }
}
