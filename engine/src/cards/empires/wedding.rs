//! An Event: a victory token and a Gold (`docs/rules/cards/empires.md`, Wedding). Its cost has
//! Debt beside the coins.

use crate::card::prelude::*;

pub(crate) struct Wedding;

impl Behavior for Wedding {
    const ID: CardId = id::WEDDING;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// The token comes with no Gold left.
fn buy(h: Hook<'_, Wedding>, buyer: Player) {
    let gold = h.state().slot_of(id::GOLD);
    let mut p = h.plan();
    p.add_vp(buyer, 1);
    if let Some(gold) = gold {
        p.gain(buyer, gold, GainTo::Discard);
    }
}

frames!(Wedding => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::WEDDING);

    fn game() -> Game {
        Game::traits(&["Festival", "Possession"], &["Wedding"], &[])
    }

    fn golds(before: &Game, g: &Game) -> u8 {
        before.count(Loc::Supply, id::GOLD) - g.count(Loc::Supply, id::GOLD)
    }

    /// `P0` with a Festival's second Buy and `treasures` played.
    fn two_buys(treasures: &[CardId]) -> Game {
        let mut g = game();
        g.arrange(P0, &[&[id::FESTIVAL], treasures].concat(), &[], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g
    }

    /// Four coins and three Debt: with Debt nothing more is bought until it is paid off.
    #[test]
    fn a_token_and_a_gold_for_coins_and_debt() {
        let mut g = two_buys(&[id::GOLD, id::GOLD, id::GOLD]);
        let before = g;
        g.step(EVENT);
        assert_eq!((golds(&before, &g), g.vp_tokens(), g.debt(P0), g.coins()), (1, [1, 0], 3, 7));
        assert!(!g.legal().contains(&EVENT), "in Debt");
        for _ in 0..3 {
            g.step(Choice::PAY_DEBT);
        }
        assert_eq!((g.debt(P0), g.coins(), g.buys()), (0, 4, 1));
        g.step(EVENT);
        assert_eq!((golds(&before, &g), g.vp_tokens(), g.debt(P0)), (2, [2, 0], 3));
    }

    #[test]
    fn with_no_gold_left_the_token_still_comes() {
        let mut g = two_buys(&[id::GOLD, id::SILVER]);
        g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD));
        g.step(EVENT);
        assert_eq!(g.vp_tokens(), [1, 0]);
    }

    /// The possessor takes the Debt and the Gold; the token stays with the possessed player.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::SILVER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        let before = g;
        g.step(EVENT);
        assert_eq!((golds(&before, &g), g.vp_tokens(), g.debt(P0), g.debt(P1)), (1, [0, 1], 3, 0));
    }
}
