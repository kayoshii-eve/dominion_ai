//! A card costing up to four is gained, then every card costs a coin less for the rest of the
//! turn, as under Bridge: each play counts, with nothing to gain too
//! (`docs/rules/cards/renaissance.md`, Inventor).

use crate::card::prelude::*;

pub(crate) struct Inventor;

impl Behavior for Inventor {
    const ID: CardId = id::INVENTOR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The gain comes first: it is chosen at the costs before this play's own cut.
fn play(h: Hook<'_, Inventor>, me: Me) {
    let mut p = h.plan();
    p.ask(GainUpToFour { owner: me.owner() });
    p.lower_costs(1);
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpToFour {
    owner: Player,
}

impl Decide<Inventor> for GainUpToFour {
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

    fn resume(self, h: Hook<'_, Inventor>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Inventor => enum Frame {
    ask GainUpToFour(GainUpToFour),
});
holds!(GainUpToFour { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Inventor", "Bridge", "Throne Room", "Ironworks", "Lost City"];

    fn cost(g: &Game, c: CardId) -> u8 {
        g.s.cost_of(g.slot(c)).coins
    }

    fn gains(g: &Game, c: CardId) -> u8 {
        g.count(Loc::Discard(P0), c)
    }

    /// The gain is offered at the costs before the cut, then every card costs a coin less, under
    /// each way of playing it.
    #[test]
    fn each_way_of_playing_it_gains_then_cuts() {
        for &host in Host::of(id::INVENTOR) {
            let mut g = hosted(host, id::INVENTOR, &[], &[]);
            assert!(!g.legal().contains(&card(id::DUCHY)), "{host:?}: a Duchy costs 5 before the cut");
            g.step(card(id::SILVER));
            host.again(&mut g);
            if host.plays() == 2 {
                assert!(g.legal().contains(&card(id::DUCHY)), "{host:?}: the first cut counts");
                g.step(card(id::DUCHY));
            }
            let n = host.plays() as u8;
            assert_eq!((cost(&g, id::PROVINCE), cost(&g, id::COPPER)), (8 - n, 0), "{host:?}");
            assert_eq!(gains(&g, id::SILVER), 1, "{host:?}");
        }
    }

    /// Bridge and Inventor lower the same costs: they add up, stop at zero and end with the turn.
    #[test]
    fn it_adds_to_bridge_and_ends_with_the_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::BRIDGE, id::INVENTOR], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::THRONE_ROOM);
        g.step(card(id::BRIDGE));
        g.play(id::INVENTOR);
        assert!(g.legal().contains(&card(id::GOLD)) && !g.legal().contains(&card(id::PROVINCE)));
        g.step(card(id::DUCHY));
        assert_eq!([id::PROVINCE, id::ESTATE, id::COPPER].map(|c| cost(&g, c)), [5, 0, 0]);
        g.next_turn();
        assert_eq!([id::PROVINCE, id::ESTATE].map(|c| cost(&g, c)), [8, 2]);
    }

    /// With no pile to gain from, the costs are lowered all the same.
    #[test]
    fn with_nothing_to_gain_it_still_cuts() {
        let mut g = Game::new(&["Inventor"]);
        g.arrange(P0, &[id::INVENTOR], &[id::COPPER; 5], &[], &[]);
        for c in [id::COPPER, id::CURSE, id::ESTATE, id::SILVER, id::INVENTOR] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        g.action_phase();
        let owned = g.s.owned(P0);
        g.play(id::INVENTOR);
        // Five empty piles: the game ends with the turn, and the costs stay as this turn left them.
        assert_eq!((cost(&g, id::PROVINCE), g.s.owned(P0)), (7, owned));
    }

    /// In a possessed turn the possessor gains the card, and the possessed player's costs fall.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&["Inventor"], &[id::INVENTOR], &[id::COPPER; 6]);
        g.play(id::INVENTOR);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (1, 0));
        assert_eq!(cost(&g, id::PROVINCE), 7);
    }
}
