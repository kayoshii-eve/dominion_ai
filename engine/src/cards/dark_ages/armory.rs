//! Gains a card costing up to 4 onto the deck (Dominion-Rules-DarkAges p.5).

use crate::card::prelude::*;

pub(crate) struct Armory;

impl Behavior for Armory {
    const ID: CardId = id::ARMORY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Armory>, me: Me) {
    h.plan().ask(Gain { owner: me.owner() });
}

/// Required while a pile offers a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gain {
    owner: Player,
}

impl Decide<Armory> for Gain {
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

    fn resume(self, h: Hook<'_, Armory>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::DeckTop);
    }
}

frames!(Armory => enum Frame {
    ask Gain(Gain),
});
holds!(Gain { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// The gain goes onto the deck, known to both players.
    #[test]
    fn gains_onto_the_deck_through_every_host() {
        for &host in Host::of(id::ARMORY) {
            let mut g = hosted(host, id::ARMORY, &[], &[]);
            let before = g.size(Loc::Deck(P0));
            for play in 0..host.plays() {
                if play == 1 {
                    host.again(&mut g);
                }
                g.refused(card(id::DUCHY));
                g.step(card(id::SILVER));
            }
            assert_eq!(g.size(Loc::Deck(P0)) - before, host.plays(), "{host:?}");
            assert_eq!(g.seen(P1, Loc::Deck(P0), id::SILVER) as u16, host.plays());
        }
    }

    #[test]
    fn with_nothing_to_gain_it_does_nothing() {
        let mut g = Game::new(&["Armory", "Village"]);
        for (c, n) in
            [(id::COPPER, 46), (id::SILVER, 40), (id::ESTATE, 8), (id::CURSE, 10), (id::VILLAGE, 10), (id::ARMORY, 9)]
        {
            g.drain(c, n);
        }
        g.arrange(P0, &[id::ARMORY], &[], &[], &[]);
        g.action_phase();
        g.play(id::ARMORY);
        assert_eq!((g.size(Loc::Deck(P0)), g.asks()), (0, None), "the turn ended with three piles empty");
    }
}
