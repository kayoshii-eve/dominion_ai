//! An Event: a Curse; when one was gained, trash a card from the hand for a victory token a
//! coin of its cost (`docs/rules/cards/empires.md`, Ritual).

use crate::card::prelude::*;

pub(crate) struct Ritual;

impl Behavior for Ritual {
    const ID: CardId = id::RITUAL;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Ritual>, buyer: Player) {
    if let Some(curse) = h.state().slot_of(id::CURSE) {
        h.plan().gain(buyer, curse, GainTo::Discard).after(Cursed { buyer });
    }
}

/// Nothing gained: the pile was empty, or in a possessed turn the possessor gained it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cursed {
    buyer: Player,
}

impl After<Ritual> for Cursed {
    fn resume(self, h: Hook<'_, Ritual>, did: Outcome) {
        if did.moved > 0 {
            h.plan().ask(TrashOne { buyer: self.buyer });
        }
    }
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    buyer: Player,
}

impl Decide<Ritual> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.buyer)
    }

    /// The coins of the cost at the time; Potion and Debt give nothing.
    fn resume(self, h: Hook<'_, Ritual>, card: Slot) {
        let coins = h.state().cost_of(card).coins;
        let mut p = h.plan();
        p.trash(self.buyer, card, Loc::Hand(self.buyer));
        p.add_vp(self.buyer, coins.min(i8::MAX as u8) as i8);
    }
}

frames!(Ritual => enum Frame {
    after Cursed(Cursed),
    ask TrashOne(TrashOne),
});
holds!(Cursed { buyer });
holds!(TrashOne { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::RITUAL);
    const RITUAL: Asker = Asker::Card(id::RITUAL);

    /// Every trash is asked, the only card in hand included.
    fn game() -> Game {
        let k = Kingdom::from_names(&["Festival", "City Quarter", "Possession"], &["Ritual"]).expect("a kingdom");
        Game::of(k, Rules { auto_single: false }, 17)
    }

    /// `P0` at its Buy decision with `coins` played and `held` still in hand.
    fn at(treasures: &[CardId], held: &[CardId]) -> Game {
        let mut g = game();
        g.buy_phase(P0, &[treasures, held].concat());
        g
    }

    fn curses(before: &Game, g: &Game) -> u8 {
        before.count(Loc::Supply, id::CURSE) - g.count(Loc::Supply, id::CURSE)
    }

    #[test]
    fn a_curse_then_a_token_a_coin_of_the_card_trashed() {
        let mut g = at(&[id::GOLD, id::SILVER], &[id::DUCHY]);
        let before = g;
        g.step(EVENT);
        assert_eq!(g.asks(), Some((P0, RITUAL, 1)));
        g.step(card(id::DUCHY));
        assert_eq!((curses(&before, &g), g.vp_tokens()), (1, [5, 0]));
    }

    /// Debt is no coin.
    #[test]
    fn a_debt_cost_gives_no_token() {
        let mut g = at(&[id::GOLD, id::SILVER], &[id::CITY_QUARTER]);
        g.step(EVENT);
        g.step(card(id::CITY_QUARTER));
        assert_eq!(g.vp_tokens(), [0, 0]);
    }

    #[test]
    fn with_no_curse_left_or_an_empty_hand() {
        let mut g = at(&[id::GOLD, id::SILVER], &[id::DUCHY]);
        g.drain(id::CURSE, 10);
        g.step(EVENT);
        assert_eq!((g.vp_tokens(), g.count(Loc::Trash, id::DUCHY)), ([0, 0], 0));

        let mut g = at(&[id::GOLD, id::SILVER], &[]);
        let before = g;
        g.step(EVENT);
        assert_eq!((curses(&before, &g), g.vp_tokens()), (1, [0, 0]));
    }

    #[test]
    fn bought_twice() {
        let mut g = game();
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::GOLD, id::DUCHY, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        let before = g;
        g.step(EVENT);
        g.step(card(id::DUCHY));
        g.step(EVENT);
        g.step(card(id::ESTATE));
        assert_eq!((curses(&before, &g), g.vp_tokens()), (2, [7, 0]));
    }

    /// The possessor gains the Curse, so the possessed player trashes nothing.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::SILVER, id::DUCHY], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        let before = g;
        g.step(EVENT);
        assert_eq!((curses(&before, &g), g.vp_tokens()), (1, [0, 0]));
        assert_ne!(g.asks().map(|a| a.1), Some(RITUAL));
    }
}
