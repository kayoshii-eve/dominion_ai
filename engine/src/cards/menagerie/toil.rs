//! An Event: one more Buy, and an Action card from the hand may be played
//! (`docs/rules/cards/menagerie.md`, Toil). The play is in the Buy phase and uses no Action.

use crate::card::prelude::*;

pub(crate) struct Toil;

impl Behavior for Toil {
    const ID: CardId = id::TOIL;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// Its hooks play a card.
impl PlaysCards for Toil {}

fn buy(h: Hook<'_, Toil>, buyer: Player) {
    let mut p = h.plan();
    p.add_buys(1);
    p.ask(PlayOne { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayOne {
    buyer: Player,
}

impl Decide<Toil> for PlayOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.buyer)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION) && !s.barred(self.buyer, c))
    }

    fn resume(self, h: Hook<'_, Toil>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.buyer, card, Loc::Hand(self.buyer), None, 1);
        }
    }
}

frames!(Toil => enum Frame {
    ask PlayOne(PlayOne),
});
holds!(PlayOne { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::TOIL);
    const ASKS: Asker = Asker::Card(id::TOIL);
    const PILES: [&str; 5] = ["Village", "Smithy", "Throne Room", "Royal Carriage", "Possession"];

    fn game() -> Game {
        let mut g = Game::traits(&PILES, &["Toil"], &[]);
        g.ask_everything();
        g
    }

    /// At P0's Buy decision with `hand`: the Treasures played, the Actions held.
    fn at(hand: &[CardId]) -> Game {
        let mut g = game();
        g.buy_phase(P0, hand);
        g
    }

    #[test]
    fn a_buy_and_an_action_from_the_hand_in_the_buy_phase() {
        let mut g = at(&[id::SILVER, id::VILLAGE, id::ESTATE]);
        g.step(EVENT);
        assert_eq!((g.asks(), g.buys(), g.coins()), (Some((P0, ASKS, 0)), 1, 0));
        assert_eq!(g.legal(), [Choice::Stop, card(id::VILLAGE)]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.count(Loc::InPlay(P0), id::VILLAGE), g.count(Loc::Hand(P0), id::COPPER)), (3, 1, 1));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)), "no Treasure after it");
    }

    #[test]
    fn with_no_action_in_hand_the_buy_alone() {
        let mut g = at(&[id::SILVER, id::ESTATE]);
        g.step(EVENT);
        assert_eq!(g.legal(), [Choice::Stop]);
        g.step(Choice::Stop);
        assert_eq!((g.asks(), g.buys()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 1));
    }

    /// Four coins: twice, the Buy it uses given back each time.
    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = at(&[id::SILVER, id::SILVER, id::VILLAGE, id::VILLAGE]);
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::VILLAGE));
        }
        assert_eq!((g.coins(), g.buys(), g.count(Loc::InPlay(P0), id::VILLAGE)), (0, 1, 2));
        assert!(!g.legal().contains(&EVENT));
    }

    #[test]
    fn a_throne_room_and_a_reshuffle_under_it() {
        let mut g = game();
        g.arrange(P0, &[id::SILVER, id::THRONE_ROOM, id::SMITHY], &[id::COPPER; 2], &[], &[id::ESTATE; 4]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::SMITHY));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (6, 0));
    }

    #[test]
    fn a_royal_carriage_replays_the_action() {
        let mut g = at(&[id::SILVER, id::VILLAGE]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.actions(), 5);
    }

    #[test]
    fn the_action_may_be_played_by_a_way() {
        let mut g = Game::traits(&PILES, &["Toil", "Way of the Ox"], &[]);
        g.ask_everything();
        g.buy_phase(P0, &[id::SILVER, id::SMITHY]);
        g.step(EVENT);
        g.step(card(id::SMITHY));
        g.step(card(id::WAY_OF_THE_OX));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (3, 0));
    }

    /// The possessor picks from the possessed player's hand.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &[id::SILVER, id::SMITHY]);
        g.step(EVENT);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::SMITHY));
        assert_eq!((g.size(Loc::Hand(P1)), g.turn().1), (3, TurnKind::Possessed));
    }
}
