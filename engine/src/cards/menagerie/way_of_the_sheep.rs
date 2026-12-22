//! A Way. Two coins in place of the played card's own instructions
//! (Menagerie rulebook 2025 p.3).

use crate::card::prelude::*;

pub(crate) struct WayOfTheSheep;

impl Behavior for WayOfTheSheep {
    const ID: CardId = id::WAY_OF_THE_SHEEP;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheSheep>, _me: Me) {
    h.plan().add_coins(2);
}

frames!(WayOfTheSheep => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_SHEEP);

    /// A game with this Way alone; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Sheep"], &[]);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    #[test]
    fn gives_two_coins_and_nothing_of_the_card() {
        let mut g = game(&["Smithy"], &[id::SMITHY], &[id::COPPER; 5], &[]);
        g.play(id::SMITHY);
        assert_eq!(g.legal(), vec![Choice::Stop, WAY]);
        g.step(WAY);
        assert_eq!((g.coins(), g.actions(), g.size(Loc::Hand(P0))), (2, 0, 0));
    }

    /// The Way of Band of Misfits' play, or else of the Supply card it plays.
    #[test]
    fn is_offered_again_to_the_supply_card_band_of_misfits_plays() {
        let mut g = game(&["Village", "Band of Misfits"], &[id::BAND_OF_MISFITS], &[id::COPPER; 5], &[]);
        g.play(id::BAND_OF_MISFITS);
        g.step(Choice::Stop);
        g.step(WAY);
        assert_eq!((g.coins(), g.actions(), g.size(Loc::Hand(P0))), (2, 0, 0));
    }
}
