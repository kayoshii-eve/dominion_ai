//! An Event: a card that is no Victory card may be trashed from the hand; one trashed, a card
//! costing up to two coins more is gained (`docs/rules/cards/menagerie.md`, Enhance).

use crate::card::prelude::*;

pub(crate) struct Enhance;

impl Behavior for Enhance {
    const ID: CardId = id::ENHANCE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Enhance>, buyer: Player) {
    h.plan().ask(TrashOne { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    buyer: Player,
}

impl Decide<Enhance> for TrashOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.buyer)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| !s.types_of(c).has(Types::VICTORY))
    }

    /// The cost is read before the trash.
    fn resume(self, h: Hook<'_, Enhance>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let cap = h.state().cost_of(card).plus(2);
        let mut p = h.plan();
        p.trash(self.buyer, card, Loc::Hand(self.buyer));
        p.ask(GainUpTo { buyer: self.buyer, cap });
    }
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    buyer: Player,
    cap: Cost,
}

impl Decide<Enhance> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Enhance>, card: Slot) {
        h.plan().gain(self.buyer, card, GainTo::Discard);
    }
}

frames!(Enhance => enum Frame {
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
});
holds!(TrashOne { buyer });
holds!(GainUpTo { buyer } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::ENHANCE);
    const ASKS: Asker = Asker::Card(id::ENHANCE);

    fn game(landscapes: &[&str]) -> Game {
        let mut g = Game::traits(&["Festival", "Village", "Possession"], landscapes, &[]);
        g.ask_everything();
        g
    }

    fn at(held: &[CardId]) -> Game {
        let mut g = game(&["Enhance"]);
        g.buy_phase(P0, held);
        g
    }

    #[test]
    fn a_card_trashed_for_one_up_to_two_coins_more() {
        let mut g = at(&[id::GOLD, id::VILLAGE, id::ESTATE]);
        g.step(EVENT);
        assert_eq!((g.asks(), g.legal()), (Some((P0, ASKS, 0)), vec![Choice::Stop, card(id::VILLAGE)]));
        g.step(card(id::VILLAGE));
        let offered = g.legal();
        assert!(offered.contains(&card(id::DUCHY)) && offered.contains(&card(id::FESTIVAL)));
        assert!(!offered.contains(&card(id::GOLD)) && !offered.contains(&Choice::Stop));
        g.step(card(id::DUCHY));
        assert_eq!((g.count(Loc::Trash, id::VILLAGE), g.count(Loc::Discard(P0), id::DUCHY)), (1, 1));
        assert_eq!((g.coins(), g.buys()), (0, 0));
    }

    #[test]
    fn nothing_without_a_trash() {
        for held in [&[id::GOLD, id::VILLAGE][..], &[id::GOLD, id::ESTATE], &[id::GOLD]] {
            let mut g = at(held);
            let trashed = g.size(Loc::Trash);
            g.step(EVENT);
            if g.asks().is_some_and(|a| a.1 == ASKS) {
                g.step(Choice::Stop);
            }
            assert_eq!((g.size(Loc::Trash), g.size(Loc::Discard(P0)), g.buys()), (trashed, 0, 0), "{held:?}");
        }
    }

    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = game(&["Enhance"]);
        let hand = [id::FESTIVAL, id::GOLD, id::GOLD, id::VILLAGE, id::VILLAGE];
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::VILLAGE));
            g.step(card(id::FESTIVAL));
        }
        assert_eq!((g.count(Loc::Trash, id::VILLAGE), g.count(Loc::Discard(P0), id::FESTIVAL)), (2, 2));
        assert_eq!((g.coins(), g.buys()), (2, 0));
    }

    #[test]
    fn a_trash_that_tomb_counts() {
        let mut g = game(&["Enhance", "Tomb"]);
        g.buy_phase(P0, &[id::GOLD, id::VILLAGE]);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        // Tomb's window, returned as a decision of its own.
        while !g.asks().is_some_and(|a| a.1 == ASKS) {
            let first = g.legal()[0];
            g.step(first);
        }
        g.step(card(id::VILLAGE));
        assert_eq!(g.vp_tokens(), [1, 0]);
    }

    /// The possessed player's card is set aside and comes back; the possessor gains.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game(&["Enhance"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &[id::GOLD, id::VILLAGE]);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        g.step(card(id::FESTIVAL));
        assert_eq!((g.size(Loc::PossessedTrash(P1)), g.count(Loc::Discard(P0), id::FESTIVAL)), (1, 1));
    }
}
