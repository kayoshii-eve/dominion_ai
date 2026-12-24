//! A Project: one more Buy at the start of each of its owner's turns
//! (Dominion-Renaissance-Rules p.8).

use crate::card::prelude::*;

pub(crate) struct Fair;

impl Behavior for Fair {
    const ID: CardId = id::FAIR;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Owned, optional: false, fire }];
}

fn fire(h: Hook<'_, Fair>, _: Fired) {
    h.plan().add_buys(1);
}

frames!(Fair => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    /// The Buy is there to use: two cards in the turn of its owner, one in the other player's.
    #[test]
    fn its_owner_buys_two_cards_a_turn() {
        let k = Kingdom::from_names(&["Village"], &["Fair"]).expect("cards the loop runs");
        let mut g = Game::of(k, Rules::default(), 5);
        g.own(P0, id::FAIR);
        g.next_turn();
        for (p, buys) in [(P1, 1), (P0, 2)] {
            g.buy_phase(p, &[id::GOLD, id::GOLD]);
            assert_eq!(g.buys(), buys);
            (0..buys).for_each(|_| g.step(card(id::SILVER)));
            assert_ne!(g.turn().0, p, "no Buy is left, and the turn is over");
        }
    }
}
