//! An Event: the buyer takes their -1 coin token, then gains two cards costing up to four
//! coins, one at a time (Dominion-Adventures-Rules p.16).

use crate::card::prelude::*;

pub(crate) struct Ball;

impl Behavior for Ball {
    const ID: CardId = id::BALL;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Ball>, buyer: Player) {
    let mut p = h.plan();
    p.give_minus_coin(buyer);
    p.ask(GainUpToFour { buyer, left: 2 });
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpToFour {
    buyer: Player,
    left: u8,
}

impl Decide<Ball> for GainUpToFour {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Ball>, card: Slot) {
        let mut p = h.plan();
        p.gain(self.buyer, card, GainTo::Discard);
        if self.left > 1 {
            p.ask(GainUpToFour { buyer: self.buyer, left: self.left - 1 });
        }
    }
}

frames!(Ball => enum Frame {
    ask GainUpToFour(GainUpToFour),
});
holds!(GainUpToFour { buyer, left });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const BALL: Choice = Choice::Card(id::BALL);

    fn at(held: &[CardId]) -> Game {
        let k = Kingdom::from_names(&["Village", "Smithy"], &["Ball"]).expect("a kingdom");
        let mut g = Game::of(k, Rules { auto_single: false }, 17);
        g.buy_phase(P0, held);
        g
    }

    #[test]
    fn two_gains_up_to_four_and_the_minus_coin_token() {
        let mut g = at(&[id::GOLD, id::GOLD]);
        g.step(BALL);
        assert!(g.legal().contains(&card(id::SMITHY)) && !g.legal().contains(&card(id::DUCHY)));
        g.step(card(id::SMITHY));
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SMITHY), g.count(Loc::Discard(P0), id::SILVER)), (1, 1));
        assert_eq!(g.tokens(P0), (0, 0, 2));
    }

    /// The next coins got are one less, from a Treasure too, and the token then goes.
    #[test]
    fn the_next_coins_are_one_less() {
        let k = Kingdom::from_names(&["Village", "Smithy"], &["Ball"]).expect("a kingdom");
        let mut g = Game::of(k, Rules { auto_single: false }, 17);
        g.set_tokens(P0, 0, 0, 2);
        g.buy_phase(P0, &[id::SILVER, id::SILVER]);
        assert_eq!((g.coins(), g.tokens(P0).2), (3, 0));
    }
}
