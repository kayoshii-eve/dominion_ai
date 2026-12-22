//! The receiver may discard a Treasure from hand; if so, they gain a Supply card costing at
//! most four coins.

use crate::card::prelude::*;

pub(crate) struct TheEarthsGift;

impl Behavior for TheEarthsGift {
    const ID: CardId = id::THE_EARTHS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheEarthsGift>, p: Player) {
    h.plan().ask(DiscardTreasure { owner: p });
}

/// The card was picked from hand just now, so the discard cannot miss.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTreasure {
    owner: Player,
}

impl Decide<TheEarthsGift> for DiscardTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, TheEarthsGift>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpTo { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<TheEarthsGift> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, a: Slot) -> bool {
        s.cost_of(a).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, TheEarthsGift>, a: Slot) {
        h.plan().gain(self.owner, a, GainTo::Discard);
    }
}

frames!(TheEarthsGift => enum Frame {
    ask DiscardTreasure(DiscardTreasure),
    ask GainUpTo(GainUpTo),
});
holds!(DiscardTreasure { owner });
holds!(GainUpTo { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn the_gain_admits_no_potion_cost() {
        let mut g = Game::new(&["Druid", "Village", "Transmute", "Vineyard"]);
        g.ask_everything();
        g.deal_boons([id::THE_EARTHS_GIFT, id::THE_SKYS_GIFT, id::THE_SEAS_GIFT]);
        g.arrange(P0, &[id::DRUID, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::DRUID);
        g.step(card(id::THE_EARTHS_GIFT));
        g.step(card(id::COPPER));
        let legal = g.legal();
        assert!(legal.contains(&card(id::VILLAGE)));
        assert!(!legal.contains(&card(id::TRANSMUTE)) && !legal.contains(&card(id::VINEYARD)));
    }
}
