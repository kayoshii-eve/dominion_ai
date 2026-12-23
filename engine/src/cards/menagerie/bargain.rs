//! An Event: a card costing up to five coins that is no Victory card, then the other player
//! gains a Horse (`docs/rules/cards/menagerie.md`, Bargain).

use crate::card::prelude::*;

use super::horse;

pub(crate) struct Bargain;

impl Behavior for Bargain {
    const ID: CardId = id::BARGAIN;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

/// The Horse is gained with nothing left for the buyer to gain, too.
fn buy(h: Hook<'_, Bargain>, buyer: Player) {
    let pile = horse::pile(h.state());
    let mut p = h.plan();
    p.ask(Choose { buyer });
    p.gain(buyer.other(), pile, GainTo::Discard);
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    buyer: Player,
}

impl Decide<Bargain> for Choose {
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

    fn resume(self, h: Hook<'_, Bargain>, card: Slot) {
        h.plan().gain(self.buyer, card, GainTo::Discard);
    }
}

frames!(Bargain => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::BARGAIN);

    fn game() -> Game {
        let mut g = Game::traits(&["Festival", "Village", "Possession"], &["Bargain"], &[]);
        g.ask_everything();
        g
    }

    #[test]
    fn a_card_up_to_five_that_is_no_victory_card_and_a_horse_to_the_other() {
        let mut g = game();
        g.buy_phase(P0, &[id::SILVER, id::SILVER]);
        g.step(EVENT);
        let offered = g.legal();
        assert!(offered.contains(&card(id::FESTIVAL)) && offered.contains(&card(id::CURSE)));
        for no in [id::DUCHY, id::ESTATE, id::GOLD] {
            assert!(!offered.contains(&card(no)), "{no:?}");
        }
        assert!(!offered.contains(&Choice::Stop), "required");
        assert_eq!(g.count(Loc::Discard(P1), id::HORSE), 0, "after the buyer's gain");
        g.step(card(id::FESTIVAL));
        let got = (g.count(Loc::Discard(P0), id::FESTIVAL), g.count(Loc::Discard(P1), id::HORSE));
        assert_eq!((got, g.coins(), g.buys()), ((1, 1), 0, 0));
    }

    #[test]
    fn with_the_horses_gone_the_card_alone() {
        let mut g = game();
        g.buy_phase(P0, &[id::SILVER, id::SILVER]);
        g.drain(id::HORSE, 30);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.size(Loc::Discard(P1))), (1, 0));
    }

    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = game();
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::GOLD], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::VILLAGE));
        }
        let got = (g.count(Loc::Discard(P0), id::VILLAGE), g.count(Loc::Discard(P1), id::HORSE));
        assert_eq!((got, g.coins(), g.buys()), ((2, 2), 0, 0));
    }

    /// The possessed player is the buyer and the possessor the other player: it gains the card in
    /// the buyer's place, and the Horse as its own.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &[id::SILVER, id::SILVER]);
        g.step(EVENT);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::VILLAGE));
        let got = (g.count(Loc::Discard(P0), id::VILLAGE), g.count(Loc::Discard(P0), id::HORSE));
        assert_eq!((got, g.count(Loc::Discard(P1), id::HORSE)), ((1, 1), 0));
    }
}
