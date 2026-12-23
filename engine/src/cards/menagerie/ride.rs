//! An Event: a Horse (`docs/rules/cards/menagerie.md`, Ride).

use crate::card::prelude::*;

use super::horse;

pub(crate) struct Ride;

impl Behavior for Ride {
    const ID: CardId = id::RIDE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

fn buy(h: Hook<'_, Ride>, buyer: Player) {
    let pile = horse::pile(h.state());
    h.plan().gain(buyer, pile, GainTo::Discard);
}

frames!(Ride => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::RIDE);

    fn game() -> Game {
        let mut g = Game::traits(&["Festival", "Possession"], &["Ride"], &[]);
        g.ask_everything();
        g
    }

    fn horses(g: &Game, p: Player) -> (u8, u8) {
        (g.count(Loc::Discard(p), id::HORSE), g.count(Loc::Supply, id::HORSE))
    }

    #[test]
    fn a_horse() {
        let mut g = game();
        g.buy_phase(P0, &[id::SILVER]);
        g.step(EVENT);
        assert_eq!((horses(&g, P0), g.coins(), g.buys()), ((1, 29), 0, 0));
        assert!(!g.legal().contains(&EVENT), "no Buy left");
    }

    #[test]
    fn bought_twice_with_exactly_the_money_and_buys() {
        let mut g = game();
        g.arrange(P0, &[id::FESTIVAL, id::SILVER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        g.step(EVENT);
        assert_eq!((horses(&g, P0), g.coins(), g.buys()), ((2, 28), 0, 0));
    }

    #[test]
    fn with_the_pile_empty_the_buy_is_used() {
        let mut g = game();
        g.buy_phase(P0, &[id::SILVER]);
        g.drain(id::HORSE, 30);
        g.step(EVENT);
        assert_eq!((horses(&g, P0), g.buys()), ((0, 0), 0));
    }

    #[test]
    fn debt_bars_the_purchase() {
        let mut g = game();
        g.buy_phase(P0, &[id::SILVER]);
        g.set_debt(P0, 1);
        assert!(!g.legal().contains(&EVENT));
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &[id::SILVER]);
        g.step(EVENT);
        assert_eq!((horses(&g, P0), horses(&g, P1).0), ((1, 29), 0));
    }
}
