//! Optionally the player puts a Treasure in hand into the trash; if so, gains into hand a Supply
//! Treasure whose cost is at most three coins above it. No trash, no gain (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Mine;

impl Behavior for Mine {
    const ID: CardId = id::MINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Mine>, me: Me) {
    h.plan().ask(TrashTreasure { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashTreasure {
    owner: Player,
}

impl Decide<Mine> for TrashTreasure {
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

    /// The cap is read before the trash step, from the card still in hand.
    fn resume(self, h: Hook<'_, Mine>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let cap = h.state().cost_of(card).plus(3);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainTreasure { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainTreasure {
    owner: Player,
    cap: Cost,
}

impl Decide<Mine> for GainTreasure {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::TREASURE) && s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Mine>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

frames!(Mine => enum Frame {
    ask TrashTreasure(TrashTreasure),
    ask GainTreasure(GainTreasure),
});
holds!(TrashTreasure { owner });
holds!(GainTreasure { owner } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn mine_in_hand(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &[], &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion2nd p.13: a Copper trashed for a Silver into hand, which can be played the same
    /// turn.
    #[test]
    fn mine_trashes_a_treasure_and_gains_one_up_to_three_dearer_into_hand() {
        let mut g = mine_in_hand(&["Mine"], &[id::MINE, id::COPPER, id::ESTATE]);
        let trash = g.count(Loc::Trash, id::COPPER);
        g.play(id::MINE);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::MINE), 0)));
        g.step(card(id::COPPER));
        assert_eq!(g.count(Loc::Trash, id::COPPER), trash + 1, "trashed before the gain is asked");
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Silver")]);
        g.refused(card(id::GOLD));
        g.refused(Choice::Stop);
        g.step(card(id::SILVER));
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 1);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::SILVER), 1, "a gain is public");
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
        assert!(g.legal().contains(&card(id::SILVER)), "playable this turn");
    }

    /// Dominion2nd p.13: the trash is optional and only a Treasure; a Silver reaches a Gold;
    /// the gain refuses a card that is no Treasure.
    #[test]
    fn mine_offers_stop_and_treasures_only() {
        let mut g = mine_in_hand(&["Mine", "Market"], &[id::MINE, id::SILVER, id::ESTATE]);
        g.play(id::MINE);
        assert_eq!(offered(&g.legal()), [None, Some("Silver")]);
        for c in [card(id::ESTATE), card(id::MINE), card(id::GOLD), Choice::Mode(0)] {
            g.refused(c);
        }
        let mut stop = g;
        stop.step(Choice::Stop);
        assert_eq!(stop.count(Loc::Hand(P0), id::SILVER), 1, "Stop trashes nothing");
        g.step(card(id::SILVER));
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Silver"), Some("Gold")]);
        g.refused(card(id::MARKET));
    }

    /// Dominion2nd p.13: no Treasure to trash, no gain: the decision has Stop only.
    #[test]
    fn mine_without_a_treasure_gains_nothing() {
        let mut g = mine_in_hand(&["Mine"], &[id::MINE, id::ESTATE]);
        g.play(id::MINE);
        assert!(g.past_actions());
        assert_eq!(g.size(Loc::Hand(P0)), 1);
    }

    /// An empty Silver pile: a Copper reaches only a Copper.
    #[test]
    fn mine_does_not_offer_an_empty_pile() {
        let mut g = mine_in_hand(&["Mine"], &[id::MINE, id::COPPER]);
        g.drain(id::SILVER, 40);
        g.play(id::MINE);
        g.step(card(id::COPPER));
        assert_eq!(g.count(Loc::Hand(P0), id::COPPER), 1, "the only choice, which the engine takes");
    }

    /// The cap holds a Potion only when the trashed card's cost does (Dominion-Alchemy-Rules p.2).
    #[test]
    fn the_cap_admits_a_potion_cost_only_after_one() {
        for (trashed, admitted) in [(id::SILVER, false), (id::PHILOSOPHERS_STONE, true)] {
            let mut g = Game::new(&["Mine", "Philosopher's Stone"]);
            g.ask_everything();
            g.arrange(P0, &[id::MINE, trashed], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.play(id::MINE);
            g.step(card(trashed));
            let legal = g.legal();
            assert!(legal.contains(&card(id::GOLD)));
            assert_eq!(legal.contains(&card(id::PHILOSOPHERS_STONE)), admitted, "after {}", trashed.name());
        }
    }
}
