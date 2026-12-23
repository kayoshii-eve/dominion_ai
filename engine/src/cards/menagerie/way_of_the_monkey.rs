//! A Way. One Buy and one coin in place of the played card's own instructions (the saved
//! Japanese wiki page on the expansion).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMonkey;

impl Behavior for WayOfTheMonkey {
    const ID: CardId = id::WAY_OF_THE_MONKEY;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheMonkey>, _me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(1);
}

frames!(WayOfTheMonkey => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// The Buy and the coin, and none of the card's three cards.
    #[test]
    fn gives_a_buy_and_a_coin() {
        let mut g = Game::traits(&["Smithy"], &["Way of the Monkey"], &[]);
        g.arrange(P0, &[id::SMITHY], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        g.step(Choice::Card(id::WAY_OF_THE_MONKEY));
        assert_eq!((g.buys(), g.coins(), g.size(Loc::Hand(P0))), (2, 1, 0));
    }
}
