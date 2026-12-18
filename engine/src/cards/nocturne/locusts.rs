//! The top deck card is trashed. A Copper or an Estate brings a Curse; any other card brings a
//! cheaper Supply card that has one of its types, and nothing when there is none
//! (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Locusts;

impl Behavior for Locusts {
    const ID: CardId = id::LOCUSTS;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Locusts>, p: Player) {
    h.plan().trash_from_deck(p, 0).after(Trashed { owner: p });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    owner: Player,
}

impl After<Locusts> for Trashed {
    fn resume(self, h: Hook<'_, Locusts>, did: Outcome) {
        let Some(was) = did.card else { return };
        let s = h.state();
        let plain = s.id(was) == id::COPPER || s.id(was) == id::ESTATE;
        let curse = s.slot_of(id::CURSE);
        let mut p = h.plan();
        if plain {
            if let Some(curse) = curse {
                p.gain(self.owner, curse, GainTo::Discard);
            }
        } else {
            p.ask(GainCheaper { owner: self.owner, was });
        }
    }
}

/// `was` is in the trash, public. Required: with no such card the decision has no legal choice
/// and ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainCheaper {
    owner: Player,
    was: Slot,
}

impl Decide<Locusts> for GainCheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let shares = s.types_of(card).has(s.types_of(self.was));
        shares && s.cost_of(card).lt(s.cost_of(self.was))
    }

    fn resume(self, h: Hook<'_, Locusts>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Locusts => enum Frame {
    after Trashed(Trashed),
    ask GainCheaper(GainCheaper),
});
holds!(Trashed { owner });
holds!(GainCheaper { owner } cards { was });

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::{Game, Rules};
    use crate::setup::Kingdom;

    /// Locusts cannot run in a game yet (receiving a Hex is a later unit), so its reader of card
    /// types is checked at the decision's legal test: when the trashed card is a Village, an
    /// Estate (cheaper) shares the Action type in the turns of the player who bought
    /// Inheritance and may be gained; in the other player's turns it shares no type.
    #[test]
    fn locusts_may_gain_an_estate_only_in_the_buyer_s_turns() {
        for (buyer, allowed) in [(Player::P0, true), (Player::P1, false)] {
            let mut g =
                Game::of(Kingdom::from_names(&["Village"], &["Inheritance"]).expect("a kingdom"), Rules::default(), 17);
            g.set_inherited(buyer);
            assert_eq!(g.turn().0, Player::P0);
            let (estate, village) = (g.slot(id::ESTATE), g.slot(id::VILLAGE));
            let ask = GainCheaper { owner: Player::P1, was: village };
            assert_eq!(ask.allows(&g.s, estate), allowed, "bought by {buyer:?}");
        }
    }
}
