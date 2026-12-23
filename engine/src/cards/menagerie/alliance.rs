//! An Event: a Province, a Duchy, an Estate, a Gold, a Silver and a Copper, in that order, each
//! while its pile has one (`docs/rules/cards/menagerie.md`, Alliance).

use crate::card::prelude::*;

pub(crate) struct Alliance;

impl Behavior for Alliance {
    const ID: CardId = id::ALLIANCE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Alliance>, buyer: Player) {
    let piles = [id::PROVINCE, id::DUCHY, id::ESTATE, id::GOLD, id::SILVER, id::COPPER]
        .map(|c| h.state().slot_of(c).expect("a base pile"));
    let mut p = h.plan();
    for pile in piles {
        p.gain(buyer, pile, GainTo::Discard);
    }
}

frames!(Alliance => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::ALLIANCE);
    const SIX: [CardId; 6] = [id::PROVINCE, id::DUCHY, id::ESTATE, id::GOLD, id::SILVER, id::COPPER];
    const TEN: [CardId; 4] = [id::GOLD, id::GOLD, id::GOLD, id::COPPER];

    fn game() -> Game {
        let mut g = Game::traits(&["Festival", "Possession"], &["Alliance"], &[]);
        g.ask_everything();
        g
    }

    fn gained(g: &Game, p: Player) -> [u8; 6] {
        SIX.map(|c| g.count(Loc::Discard(p), c))
    }

    #[test]
    fn one_of_each_the_copper_last() {
        let mut g = game();
        g.buy_phase(P0, &TEN);
        g.step(EVENT);
        assert_eq!((gained(&g, P0), g.top_of_discard(P0)), ([1; 6], Some(id::COPPER)));
        assert_eq!((g.coins(), g.buys()), (0, 0));
    }

    #[test]
    fn an_empty_pile_is_passed_over() {
        let mut g = game();
        g.buy_phase(P0, &TEN);
        g.drain(id::DUCHY, 8);
        g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD));
        g.step(EVENT);
        assert_eq!(gained(&g, P0), [1, 0, 1, 0, 1, 1]);
    }

    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = game();
        let hand = [id::FESTIVAL, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD];
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        g.step(EVENT);
        assert_eq!((gained(&g, P0), g.coins(), g.buys()), ([2; 6], 0, 0));
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &TEN);
        g.step(EVENT);
        assert_eq!((gained(&g, P0), gained(&g, P1)), ([1; 6], [0; 6]));
    }
}
