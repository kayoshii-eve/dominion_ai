//! A receiver holding at least five cards discards one Action or Treasure; holding neither
//! kind, they show the hand instead (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Fear;

impl Behavior for Fear {
    const ID: CardId = id::FEAR;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Fear>, p: Player) {
    let s = h.state();
    if h.hand_size(p) < 5 {
        return;
    }
    let any = s.any(Loc::Hand(p), &|c| s.types_of(c).has(Types::ACTION.with(Types::TREASURE)));
    let mut plan = h.plan();
    if any {
        plan.ask(DiscardOne { owner: p });
    } else {
        plan.reveal_hand(p);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOne {
    owner: Player,
}

impl Decide<Fear> for DiscardOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Slot) -> bool {
        s.types_of(a).has(Types::ACTION.with(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, Fear>, a: Slot) {
        h.plan().discard(self.owner, a, Loc::Hand(self.owner));
    }
}

frames!(Fear => enum Frame {
    ask DiscardOne(DiscardOne),
});
holds!(DiscardOne { owner });

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::{Game, Rules};
    use crate::setup::Kingdom;

    /// Fear cannot run in a game yet (receiving a Hex is a later unit), so its reader of card
    /// types is checked at the decision's legal test: in the turns of the player who bought
    /// Inheritance, an Estate in a receiver's hand is an Action and may be discarded; in the
    /// other player's turns it is not.
    #[test]
    fn fear_may_discard_an_estate_only_in_the_buyer_s_turns() {
        for (buyer, allowed) in [(Player::P0, true), (Player::P1, false)] {
            let mut g =
                Game::of(Kingdom::from_names(&["Village"], &["Inheritance"]).expect("a kingdom"), Rules::default(), 17);
            g.set_inherited(buyer);
            assert_eq!(g.turn().0, Player::P0);
            let estate = g.slot(id::ESTATE);
            assert_eq!(DiscardOne { owner: Player::P1 }.allows(&g.s, estate), allowed, "bought by {buyer:?}");
        }
    }
}
