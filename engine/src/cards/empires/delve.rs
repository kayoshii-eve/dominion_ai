//! An Event: one more Buy, and a Silver (`docs/rules/cards/empires.md`, Delve).

use crate::card::prelude::*;

pub(crate) struct Delve;

impl Behavior for Delve {
    const ID: CardId = id::DELVE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// The Buy comes even with no Silver left.
fn buy(h: Hook<'_, Delve>, buyer: Player) {
    let silver = h.state().slot_of(id::SILVER);
    let mut p = h.plan();
    p.add_buys(1);
    if let Some(silver) = silver {
        p.gain(buyer, silver, GainTo::Discard);
    }
}

frames!(Delve => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::DELVE);

    fn game() -> Game {
        Game::traits(&["Possession"], &["Delve"], &[])
    }

    /// Bought twice with exactly the coins: the Buy it uses comes back, and no Treasure is
    /// played after it.
    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = game();
        g.buy_phase(P0, &[id::SILVER, id::SILVER]);
        g.step(EVENT);
        assert_eq!((g.buys(), g.coins(), g.count(Loc::Discard(P0), id::SILVER)), (1, 2, 1));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
        g.step(EVENT);
        assert_eq!((g.buys(), g.coins(), g.count(Loc::Discard(P0), id::SILVER)), (1, 0, 2));
        assert!(!g.legal().contains(&EVENT), "no coins left");
    }

    /// With no Silver left the Buy still comes.
    #[test]
    fn with_no_silver_left() {
        let mut g = game();
        g.buy_phase(P0, &[id::COPPER, id::COPPER]);
        g.drain(id::SILVER, g.count(Loc::Supply, id::SILVER));
        g.step(EVENT);
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::SILVER)), (1, 0));
    }

    /// In a possessed turn the possessor gains the Silver.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::SILVER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(EVENT);
        assert_eq!(g.turn().1, TurnKind::Possessed);
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (1, 0));
    }
}
