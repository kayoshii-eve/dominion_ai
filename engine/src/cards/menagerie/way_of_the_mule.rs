//! A Way. One Action and one coin in place of the played card's own instructions (the saved
//! Japanese wiki page on the expansion).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMule;

impl Behavior for WayOfTheMule {
    const ID: CardId = id::WAY_OF_THE_MULE;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheMule>, _me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_coins(1);
}

frames!(WayOfTheMule => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// The Action and the coin, and none of the card's three cards.
    #[test]
    fn gives_an_action_and_a_coin() {
        let mut g = Game::traits(&["Smithy"], &["Way of the Mule"], &[]);
        g.arrange(P0, &[id::SMITHY], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        g.step(Choice::Card(id::WAY_OF_THE_MULE));
        assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (1, 1, 0));
    }
}
