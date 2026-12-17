//! The player gains a Supply card whose cost is at most four coins (Dominion2nd p.14).

use crate::card::prelude::*;

pub(crate) struct Workshop;

impl Behavior for Workshop {
    const ID: CardId = id::WORKSHOP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Workshop>, me: Me) {
    h.plan().ask(GainUpTo { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<Workshop> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Workshop>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Workshop => enum Frame {
    ask GainUpTo(GainUpTo),
});
holds!(GainUpTo { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn workshop_played() -> Game {
        let mut g = Game::new(&["Workshop", "Market", "Smithy"]);
        g.arrange(P0, &[id::WORKSHOP], &[], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        g
    }

    /// Dominion2nd p.14: a Supply card costing up to four, required, into the discard pile.
    /// Offered: each Supply pile with a card at that cost; refused: dearer cards, Stop, a mode.
    #[test]
    fn workshop_gains_a_supply_card_of_cost_four_or_less() {
        let mut g = workshop_played();
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::WORKSHOP), 0)));
        let cheap = [Some("Copper"), Some("Silver"), Some("Estate"), Some("Curse"), Some("Workshop"), Some("Smithy")];
        assert_eq!(offered(&g.legal()), cheap);
        for c in [card(id::GOLD), card(id::DUCHY), card(id::MARKET), Choice::Stop, Choice::Mode(0)] {
            g.refused(c);
        }
        g.accepted(&g.legal());
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::Discard(P0), id::SMITHY), g.top_of_discard(P0)), (1, Some(id::SMITHY)));
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::SMITHY), 1, "a gain is public");
        assert_eq!(g.count(Loc::Supply, id::SMITHY), 9);
    }

    /// An empty Supply pile is not offered.
    #[test]
    fn workshop_does_not_offer_an_empty_pile() {
        let mut g = Game::new(&["Workshop"]);
        g.drain(id::SILVER, 40);
        g.arrange(P0, &[id::WORKSHOP], &[], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        assert!(!g.legal().contains(&card(id::SILVER)));
        g.refused(card(id::SILVER));
    }
}
