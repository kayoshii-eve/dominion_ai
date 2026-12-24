//! The State Fool gives. At the start of its holder's turn, the holder may discard a card to
//! receive the next Boon (Dominion-Nocturne-Rules p.6, p.10).

use crate::card::prelude::*;

pub(crate) struct LostInTheWoods;

impl Behavior for LostInTheWoods {
    const ID: CardId = id::LOST_IN_THE_WOODS;
    const TRIGGERS: &'static [Trigger<Self>] = &[Trigger {
        when: When::StartOfTurn,
        live: Live::Held(Held::State(StateCard::LostInTheWoods)),
        optional: true,
        fire: start,
    }];
}

fn start(h: Hook<'_, LostInTheWoods>, f: Fired) {
    h.plan().ask(Discard { owner: f.player });
}

/// Required once the State was chosen: with an empty hand the decision ends and nothing happens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Decide<LostInTheWoods> for Discard {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, LostInTheWoods>, card: Slot) {
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        p.receive_boon(self.owner);
    }
}

frames!(LostInTheWoods => enum Frame {
    ask Discard(Discard),
});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::ids::StateCard;
    use crate::selfcheck::kit::*;

    const LOST: Asker = Asker::Card(id::LOST_IN_THE_WOODS);

    /// P0 holds the State at the start of its next turn, with The Sea's Gift on top of the Boons.
    fn next_turn_of_the_holder() -> Game {
        let mut g = Game::new(&["Fool"]);
        g.hold(P0, StateCard::LostInTheWoods);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        g.action_phase();
        g.next_turn();
        g.next_turn();
        assert_eq!(g.turn().0, P0);
        g
    }

    /// Dominion-Nocturne-Rules p.6, p.10: at the start of the holder's turn, discard a card to
    /// receive a Boon, or not; once a turn.
    #[test]
    fn a_card_for_a_boon_once_at_the_start_of_the_turn() {
        let mut g = next_turn_of_the_holder();
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Start), 1)));
        assert_eq!(g.legal(), [Choice::Stop, card(id::LOST_IN_THE_WOODS)]);
        g.step(card(id::LOST_IN_THE_WOODS));
        assert_eq!(g.asks().map(|a| a.1), Some(LOST));
        let first = g.legal()[0];
        g.step(first);
        assert_eq!((g.size(Loc::Hand(P0)), g.boon_discard().len()), (5, 12), "one discarded, one drawn, the Boon back");
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)), "not offered again");
    }

    #[test]
    fn declined_it_does_nothing() {
        let mut g = next_turn_of_the_holder();
        let deck = g.boon_deck();
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.boon_deck()), (5, deck));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
    }
}
