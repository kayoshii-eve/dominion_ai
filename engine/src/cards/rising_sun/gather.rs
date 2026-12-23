//! An Event: a card costing exactly 3 coins is gained, then one of 4, then one of 5
//! (`docs/rules/cards/rising_sun.md`, Gather).

use crate::card::prelude::*;

pub(crate) struct Gather;

impl Behavior for Gather {
    const ID: CardId = id::GATHER;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Gather>, buyer: Player) {
    let mut p = h.plan();
    for coins in 3..=5 {
        p.ask(GainExactly { buyer, coins });
    }
}

/// Required when a card costs exactly `coins`, with no Potion or Debt; otherwise skipped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainExactly {
    buyer: Player,
    coins: u8,
}

impl Decide<Gather> for GainExactly {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == Cost::coins(self.coins)
    }

    fn resume(self, h: Hook<'_, Gather>, card: Slot) {
        h.plan().gain(self.buyer, card, GainTo::Discard);
    }
}

frames!(Gather => enum Frame {
    ask GainExactly(GainExactly),
});
holds!(GainExactly { buyer, coins });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::GATHER);
    const PILES: [&str; 4] = ["Village", "Smithy", "Market", "Familiar"];

    fn game(piles: &[&str]) -> Game {
        let k = Kingdom::from_names(piles, &["Gather"]).expect("a kingdom");
        Game::of(k, Rules::default(), 17)
    }

    /// The Buy decision of P0 with `golds` Golds and `coppers` Coppers played.
    fn buy_phase(piles: &[&str], golds: u8, coppers: u8) -> Game {
        let mut g = game(piles);
        let mut hand = vec![id::GOLD; golds.into()];
        hand.extend(vec![id::COPPER; coppers.into()]);
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g
    }

    fn gained(g: &Game) -> Vec<u8> {
        [id::VILLAGE, id::SMITHY, id::MARKET].map(|c| g.count(Loc::Discard(P0), c)).to_vec()
    }

    #[test]
    fn gains_three_four_and_five_in_order() {
        let mut g = buy_phase(&PILES, 2, 1);
        g.step(EVENT);
        g.refused(card(id::SMITHY));
        g.step(card(id::VILLAGE));
        g.refused(card(id::VILLAGE));
        g.step(card(id::SMITHY));
        g.step(card(id::MARKET));
        assert_eq!((gained(&g), g.coins(), g.turn().0), (vec![1, 1, 1], 0, P1));
    }

    /// Nothing of 3 is left: the other two are gained. A Potion cost counts as none.
    #[test]
    fn a_cost_with_no_card_is_passed_over() {
        let mut g = buy_phase(&PILES, 2, 1);
        for c in [id::VILLAGE, id::SILVER] {
            g.drain(c, if c == id::SILVER { 40 } else { 10 });
        }
        g.step(EVENT);
        g.step(card(id::SMITHY));
        g.step(card(id::MARKET));
        assert_eq!(gained(&g), [0, 1, 1]);
        assert_eq!(g.count(Loc::Discard(P0), id::FAMILIAR), 0);
    }

    #[test]
    fn bought_twice_with_the_money_for_both() {
        let mut g = game(&["Village", "Smithy", "Market", "Rice"]);
        // Smithy alone costs 4 here, and a choice of one card would be made by the run loop.
        g.ask_everything();
        let hand = [id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::COPPER, id::RICE];
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.play(id::RICE);
        g.until(P0, Phase::Buy);
        assert_eq!((g.coins(), g.buys()), (14, 2));
        g.step(EVENT);
        for c in [id::VILLAGE, id::SMITHY, id::MARKET] {
            g.step(card(c));
        }
        assert_eq!((g.coins(), g.buys()), (7, 1));
        g.step(EVENT);
        for c in [id::VILLAGE, id::SMITHY, id::MARKET] {
            g.step(card(c));
        }
        assert_eq!((g.coins(), g.buys()), (0, 0));
    }

    #[test]
    fn with_cheap_the_costs_move() {
        let k = Kingdom::from_names(&["Village", "Smithy", "Market"], &["Gather"]);
        let k = k.and_then(|k| k.with_trait("Cheap", "Market")).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        g.step(card(id::MARKET));
        assert_eq!(gained(&g), [1, 0, 1], "a Market costs 4 and nothing costs 5");
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains_them() {
        let k = Kingdom::from_names(&["Village", "Smithy", "Market", "Possession"], &["Gather"]);
        let mut g = Game::of(k.expect("a kingdom"), Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(EVENT);
        for c in [id::VILLAGE, id::SMITHY, id::MARKET] {
            g.step(card(c));
        }
        assert_eq!([id::VILLAGE, id::SMITHY, id::MARKET].map(|c| g.count(Loc::Discard(P0), c)), [1, 1, 1]);
    }
}
