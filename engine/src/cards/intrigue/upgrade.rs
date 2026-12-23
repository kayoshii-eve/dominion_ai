//! A card and an Action; a card of the hand is trashed, and a card costing exactly one coin
//! more is gained, if there is one.

use crate::card::prelude::*;

pub(crate) struct Upgrade;

impl Behavior for Upgrade {
    const ID: CardId = id::UPGRADE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Upgrade>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(TrashOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Upgrade> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Upgrade>, card: Slot) {
        let cost = h.state().cost_of(card).plus(1);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainExactly { owner: self.owner, cost });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainExactly {
    owner: Player,
    cost: Cost,
}

impl Decide<Upgrade> for GainExactly {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == self.cost
    }

    fn resume(self, h: Hook<'_, Upgrade>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Upgrade => enum Frame {
    ask TrashOne(TrashOne),
    ask GainExactly(GainExactly),
});
holds!(TrashOne { owner });
holds!(GainExactly { owner } cards { cost });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Upgrade", "Throne Room"]);
        g.ask_everything();
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    /// Exactly one coin more: an Estate (2) gives a Silver (3); a Gold (6) has nothing at 7.
    #[test]
    fn gains_at_exactly_one_more() {
        let mut g = played(&[id::UPGRADE, id::ESTATE]);
        g.play(id::UPGRADE);
        g.step(card(id::ESTATE));
        g.step(card(id::SILVER));
        assert_eq!((g.actions(), g.count(Loc::Discard(P0), id::SILVER)), (1, 1));

        let mut g = played(&[id::UPGRADE, id::GOLD]);
        g.play(id::UPGRADE);
        g.step(card(id::GOLD));
        assert_eq!(g.size(Loc::Discard(P0)), 0);
    }

    /// Under Throne Room the whole of it happens twice.
    #[test]
    fn under_throne_room() {
        let mut g = played(&[id::THRONE_ROOM, id::UPGRADE, id::PROVINCE, id::PROVINCE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::UPGRADE));
        g.step(card(id::PROVINCE));
        g.step(card(id::PROVINCE));
        assert_eq!((g.count(Loc::Hand(P0), id::PROVINCE), g.actions()), (0, 2));
    }

    /// The gain costs one coin more and the same Potions: an Estate gives no Familiar (3 and a
    /// Potion), a University (2 and a Potion) gives a Familiar and no Silver.
    #[test]
    fn a_potion_is_part_of_the_cost() {
        let trashed = |c: CardId| {
            let mut g = Game::new(&["Upgrade", "Familiar", "University"]);
            g.ask_everything();
            g.arrange(P0, &[id::UPGRADE, c], &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            g.play(id::UPGRADE);
            g.step(card(c));
            g
        };
        let g = trashed(id::ESTATE);
        g.refused(card(id::FAMILIAR));
        let g = trashed(id::UNIVERSITY);
        g.refused(card(id::SILVER));
        assert!(g.legal().contains(&card(id::FAMILIAR)));
    }
}
