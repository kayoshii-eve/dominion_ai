//! An Event: with no Action in play, an Action costing up to 5 coins is gained
//! (`docs/rules/cards/rising_sun.md`, Amass).

use crate::card::prelude::*;

pub(crate) struct Amass;

impl Behavior for Amass {
    const ID: CardId = id::AMASS;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Amass>, buyer: Player) {
    let actions = h.state().count_of_type(Loc::InPlay(buyer), Types::ACTION);
    let mut p = h.plan();
    if actions == 0 {
        p.ask(GainAction { buyer });
    }
}

/// Required when a card qualifies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAction {
    buyer: Player,
}

impl Decide<Amass> for GainAction {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.in_supply(card) && s.types_of(card).has(Types::ACTION) && s.cost_of(card).le(Cost::coins(5))
    }

    fn resume(self, h: Hook<'_, Amass>, card: Slot) {
        h.plan().gain(self.buyer, card, GainTo::Discard);
    }
}

frames!(Amass => enum Frame {
    ask GainAction(GainAction),
});
holds!(GainAction { buyer });

#[cfg(test)]
mod tests {
    use crate::decision::Asker;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::{Counter, Step};

    const EVENT: Choice = Choice::Card(id::AMASS);
    fn game() -> Game {
        let piles = ["Village", "Laboratory", "Caravan", "Gardens", "Market", "Rice", "Nobles"];
        let k = Kingdom::from_names(&piles, &["Amass"]).expect("a kingdom");
        Game::of(k, Rules::default(), 17)
    }

    /// The Buy decision with `coins` Coppers played, after `actions` from the hand.
    fn buy_phase(actions: &[CardId], coins: u8) -> Game {
        let mut g = game();
        let mut hand = actions.to_vec();
        hand.extend(vec![id::COPPER; coins.into()]);
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        for &c in actions {
            g.play(c);
        }
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.run_steps(&[Step::Counter(Counter::Buys(1))]);
        g
    }

    #[test]
    fn gains_an_action_up_to_five_with_no_action_in_play() {
        let mut g = buy_phase(&[], 2);
        g.step(EVENT);
        assert_eq!(g.legal().len(), 4, "Village, Laboratory, Caravan, Market: {:?}", g.legal());
        g.refused(card(id::GARDENS));
        g.refused(card(id::NOBLES));
        g.step(card(id::LABORATORY));
        assert_eq!((g.count(Loc::Discard(P0), id::LABORATORY), g.buys(), g.coins()), (1, 1, 0));
    }

    #[test]
    fn an_action_in_play_leaves_the_purchase_alone() {
        let mut g = buy_phase(&[id::VILLAGE], 2);
        g.step(EVENT);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Buy)), "nothing is asked");
        assert_eq!((g.size(Loc::Discard(P0)), g.buys(), g.coins()), (0, 1, 1), "Village draws a Copper");
    }

    /// Rice gives the second Buy with no Action in play: bought twice with exactly the money and
    /// Buys, and no Treasure after the first.
    #[test]
    fn bought_twice_in_a_turn() {
        let mut g = game();
        let hand = [id::RICE, id::COPPER, id::COPPER, id::COPPER, id::SILVER];
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        for _ in 0..3 {
            g.play(id::COPPER);
        }
        g.play(id::RICE);
        g.until(P0, Phase::Buy);
        assert_eq!((g.coins(), g.buys()), (4, 2));
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        g.refused(card(id::SILVER));
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.turn().0), (2, P1));
    }

    /// A Duration left in play from the turn before is an Action in play.
    #[test]
    fn a_duration_of_the_turn_before_counts() {
        let mut g = buy_phase(&[id::CARAVAN], 0);
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::COPPER, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.run_steps(&[Step::Counter(Counter::Buys(1))]);
        g.step(EVENT);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Buy)), "nothing is asked");
        assert_eq!(g.size(Loc::Discard(P0)), 0);
    }

    #[test]
    fn with_no_action_left_to_gain_the_event_is_still_bought() {
        let mut g = buy_phase(&[], 2);
        for c in [id::VILLAGE, id::LABORATORY, id::CARAVAN, id::MARKET] {
            g.drain(c, 10);
        }
        g.step(EVENT);
        assert_eq!((g.size(Loc::Discard(P0)), g.buys()), (0, 1));
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains_it() {
        let k = Kingdom::from_names(&["Village", "Smithy", "Possession"], &["Amass"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::COPPER, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.run_steps(&[Step::Counter(Counter::Buys(1))]);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
    }
}
