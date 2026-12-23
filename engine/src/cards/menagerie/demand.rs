//! An Event: a Horse, then a card costing up to four coins, both onto the deck
//! (`docs/rules/cards/menagerie.md`, Demand). The Horse goes on first, so the card lies on top.

use crate::card::prelude::*;

use super::horse;

pub(crate) struct Demand;

impl Behavior for Demand {
    const ID: CardId = id::DEMAND;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

fn buy(h: Hook<'_, Demand>, buyer: Player) {
    let pile = horse::pile(h.state());
    let mut p = h.plan();
    p.gain(buyer, pile, GainTo::DeckTop);
    p.ask(Choose { buyer });
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    buyer: Player,
}

impl Decide<Demand> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Demand>, card: Slot) {
        h.plan().gain(self.buyer, card, GainTo::DeckTop);
    }
}

frames!(Demand => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::DEMAND);
    const FIVE: [CardId; 2] = [id::GOLD, id::SILVER];

    fn game() -> Game {
        let mut g = Game::traits(&["Festival", "Village", "Smithy", "Possession"], &["Demand"], &[]);
        g.ask_everything();
        g
    }

    /// The two top cards of P0's deck.
    fn top(g: &Game) -> [Option<Slot>; 2] {
        [g.s.known_top(P0, 0), g.s.known_top(P0, 1)]
    }

    #[test]
    fn a_horse_and_then_the_card_on_top_of_it() {
        let mut g = game();
        g.buy_phase(P0, &FIVE);
        g.step(EVENT);
        let offered = g.legal();
        assert!(offered.contains(&card(id::SMITHY)) && !offered.contains(&card(id::FESTIVAL)));
        assert!(!offered.contains(&Choice::Stop), "required");
        g.step(card(id::SMITHY));
        assert_eq!(top(&g), [Some(g.slot(id::SMITHY)), Some(g.slot(id::HORSE))]);
        assert_eq!((g.known(P1, Loc::Deck(P0)), g.coins(), g.buys()), (2, 0, 0));
    }

    #[test]
    fn with_the_horses_gone_the_card_alone() {
        let mut g = game();
        g.buy_phase(P0, &FIVE);
        g.drain(id::HORSE, 30);
        g.step(EVENT);
        g.step(card(id::SILVER));
        assert_eq!((g.size(Loc::Deck(P0)), top(&g)[0]), (6, Some(g.slot(id::SILVER))));
    }

    #[test]
    fn with_no_deck_the_two_are_the_deck() {
        let mut g = game();
        g.arrange(P0, &FIVE, &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        assert_eq!(g.size(Loc::Deck(P0)), 2);
    }

    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = game();
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::GOLD, id::SILVER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::SILVER));
        }
        let got = (g.count(Loc::Deck(P0), id::HORSE), g.count(Loc::Deck(P0), id::SILVER));
        assert_eq!((got, g.coins(), g.buys()), ((2, 2), 0, 0));
    }

    /// Both know the two cards and their order, whatever lies under them.
    #[test]
    fn two_worlds_read_the_order_alike() {
        let worlds = [[id::ESTATE, id::CURSE], [id::CURSE, id::ESTATE]].map(|[held, under]| {
            let mut g = game();
            g.arrange(P0, &[id::GOLD, id::SILVER, held], &[under], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(g.turn().0, Phase::Buy);
            g.step(EVENT);
            g.step(card(id::VILLAGE));
            g
        });
        for g in &worlds {
            assert_eq!(g.known(P1, Loc::Deck(P0)), 2);
        }
        assert_eq!(worlds[0].s.observe(P1), worlds[1].s.observe(P1));
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains_both() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &FIVE);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        let got = (g.count(Loc::Discard(P0), id::HORSE), g.count(Loc::Discard(P0), id::VILLAGE));
        assert_eq!((got, g.count(Loc::Deck(P1), id::HORSE)), ((1, 1), 0));
    }
}
