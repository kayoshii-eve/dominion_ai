//! An Event: two Coppers, then a card costing up to five coins that is no Victory card
//! (`docs/rules/cards/empires.md`, Banquet).

use crate::card::prelude::*;

pub(crate) struct Banquet;

impl Behavior for Banquet {
    const ID: CardId = id::BANQUET;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// The last gain happens with the Copper pile empty too.
fn buy(h: Hook<'_, Banquet>, buyer: Player) {
    let copper = h.state().slot_of(id::COPPER);
    let mut p = h.plan();
    if let Some(copper) = copper {
        p.gain(buyer, copper, GainTo::Discard);
        p.gain(buyer, copper, GainTo::Discard);
    }
    p.ask(Choose { buyer });
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    buyer: Player,
}

impl Decide<Banquet> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        !s.types_of(card).has(Types::VICTORY) && s.cost_of(card).le(Cost::coins(5))
    }

    fn resume(self, h: Hook<'_, Banquet>, card: Slot) {
        h.plan().gain(self.buyer, card, GainTo::Discard);
    }
}

frames!(Banquet => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::BANQUET);
    const ASKS: Asker = Asker::Card(id::BANQUET);

    fn game() -> Game {
        let k = Kingdom::from_names(&["Festival", "Village", "City Quarter", "Possession"], &["Banquet"])
            .expect("a kingdom");
        Game::of(k, Rules { auto_single: false }, 17)
    }

    /// `P0` at its Buy decision with three coins.
    fn at() -> Game {
        let mut g = game();
        g.buy_phase(P0, &[id::GOLD]);
        g
    }

    fn gained(g: &Game, c: CardId) -> u8 {
        g.count(Loc::Discard(P0), c)
    }

    #[test]
    fn two_coppers_then_a_card_up_to_five_that_is_no_victory_card() {
        let mut g = at();
        g.step(EVENT);
        assert_eq!((g.asks(), gained(&g, id::COPPER)), (Some((P0, ASKS, 0)), 2));
        let offered = g.legal();
        assert!(offered.contains(&card(id::FESTIVAL)) && offered.contains(&card(id::CURSE)));
        for no in [id::DUCHY, id::ESTATE, id::GOLD, id::CITY_QUARTER] {
            assert!(!offered.contains(&card(no)), "{no:?}");
        }
        g.step(card(id::FESTIVAL));
        assert_eq!(gained(&g, id::FESTIVAL), 1);
    }

    #[test]
    fn with_one_copper_or_none_left_the_card_is_still_gained() {
        for left in [0, 1] {
            let mut g = at();
            let n = g.count(Loc::Supply, id::COPPER);
            g.drain(id::COPPER, n - left);
            g.step(EVENT);
            g.step(card(id::VILLAGE));
            assert_eq!((gained(&g, id::COPPER), gained(&g, id::VILLAGE)), (left, 1));
        }
    }

    #[test]
    fn bought_twice() {
        let mut g = game();
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::GOLD], &[], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::VILLAGE));
        }
        assert_eq!((gained(&g, id::COPPER), gained(&g, id::VILLAGE), g.coins()), (4, 2, 2));
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::GOLD], &[id::SILVER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &[id::GOLD]);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        assert_eq!((gained(&g, id::COPPER), gained(&g, id::VILLAGE)), (2, 1));
    }
}
