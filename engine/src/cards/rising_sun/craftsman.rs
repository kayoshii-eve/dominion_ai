//! Two Debt, then a card costing up to five, which must be taken when there is one
//! (`docs/rules/cards/rising_sun.md`, Craftsman).

use crate::card::prelude::*;

pub(crate) struct Craftsman;

impl Behavior for Craftsman {
    const ID: CardId = id::CRAFTSMAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Craftsman>, me: Me) {
    let mut p = h.plan();
    p.take_debt(2);
    p.ask(GainUpTo { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<Craftsman> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(5))
    }

    fn resume(self, h: Hook<'_, Craftsman>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Craftsman => enum Frame {
    ask GainUpTo(GainUpTo),
});
holds!(GainUpTo { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Craftsman", "Engineer", "Transmute", "Highway"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g
    }

    /// RisingSun-2024 p.3 and p.5: two Debt, and a card costing up to five with neither Debt nor
    /// a Potion, which must be taken.
    #[test]
    fn two_debt_and_a_card_up_to_five() {
        let mut g = ready(&[id::CRAFTSMAN]);
        g.set_debt(P0, 1);
        g.play(id::CRAFTSMAN);
        assert_eq!(g.debt(P0), 3);
        let legal = g.legal();
        for (c, may) in [(id::DUCHY, true), (id::GOLD, false), (id::ENGINEER, false), (id::TRANSMUTE, false)] {
            assert_eq!(legal.contains(&card(c)), may, "{c:?}");
        }
        assert!(!legal.contains(&Choice::Stop));
        g.step(card(id::DUCHY));
        assert_eq!(g.count(Loc::Discard(P0), id::DUCHY), 1);
    }

    #[test]
    fn the_cost_is_read_when_the_card_is_chosen() {
        let mut g = ready(&[id::HIGHWAY, id::CRAFTSMAN]);
        g.play(id::HIGHWAY);
        g.play(id::CRAFTSMAN);
        assert!(g.legal().contains(&card(id::GOLD)));
    }

    #[test]
    fn with_no_card_to_gain_the_debt_comes_alone() {
        let mut g = ready(&[id::CRAFTSMAN, id::COPPER]);
        for c in [id::COPPER, id::SILVER, id::ESTATE, id::DUCHY, id::CURSE, id::POTION, id::CRAFTSMAN, id::HIGHWAY] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        g.play(id::CRAFTSMAN);
        assert_eq!(
            (g.debt(P0), g.size(Loc::Discard(P0)), g.asks()),
            (2, 0, Some((P0, Asker::Turn(Phase::Treasure), 0)))
        );
    }

    #[test]
    fn each_way_of_playing_it_takes_two_debt_each_play() {
        for &host in Host::of(id::CRAFTSMAN) {
            let mut g = hosted(host, id::CRAFTSMAN, &[], &[]);
            for _ in 0..host.plays() {
                g.step(card(id::SILVER));
                if g.legal().contains(&card(id::ROYAL_CARRIAGE)) {
                    host.again(&mut g);
                }
            }
            let n = host.plays();
            assert_eq!((g.debt(P0), g.count(Loc::Discard(P0), id::SILVER) as u16), (2 * u32::from(n), n), "{host:?}");
        }
        let mut g = Game::mouse(&["Village"], "Craftsman", Default::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        g.step(card(id::SILVER));
        assert_eq!((g.debt(P0), g.count(Loc::Discard(P0), id::SILVER)), (2, 1));
    }

    /// Possession: the possessor takes both the Debt and the card.
    #[test]
    fn in_a_possessed_turn_the_possessor_takes_both() {
        let mut g = possessed(&["Craftsman"], &[id::CRAFTSMAN], &[id::COPPER; 8]);
        g.play(id::CRAFTSMAN);
        g.step(card(id::SILVER));
        assert_eq!((g.debt(P0), g.debt(P1), g.count(Loc::Discard(P0), id::SILVER)), (2, 0, 1));
    }
}
