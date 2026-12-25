//! An Event: its buyer gains a Loot (`docs/rules/cards/plunder.md`, Looting).

use crate::card::prelude::*;

pub(crate) struct Looting;

impl Behavior for Looting {
    const ID: CardId = id::LOOTING;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const COMPANIONS: &'static [Companion] = LOOT;
}

fn buy(h: Hook<'_, Looting>, buyer: Player) {
    let loots = loot_pile(h.state());
    h.plan().gain_top(buyer, loots, GainTo::Discard);
}

frames!(Looting => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.11: six coins, no gain of a bought card, a Loot to the discard pile.
    #[test]
    fn its_buyer_gains_a_loot() {
        let mut g = Game::loots(&["Hoard"], &["Looting"]);
        g.buy_phase(P0, &[id::GOLD, id::HOARD, id::COPPER]);
        assert_eq!(g.coins(), 6);
        g.set_buys(2);
        g.step(card(id::LOOTING));
        let loot = g.top_of_discard(P0).expect("a Loot");
        assert!(crate::ids::info(loot).types.has(crate::ids::Types::LOOT), "{}", loot.name());
        assert_eq!((g.coins(), g.size(Loc::Discard(P0))), (0, 1), "it is not bought: no Gold by Hoard");
    }
}
