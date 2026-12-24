//! Four points. Gained, it brings a Duchy or three Estates, at the gainer's choice, an empty pile
//! included (Dominion-Empires-Rules p.5, p.7).

use crate::card::prelude::*;

pub(crate) struct SprawlingCastle;

impl Behavior for SprawlingCastle {
    const ID: CardId = id::SPRAWLING_CASTLE;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    4
}

fn gained(h: Hook<'_, SprawlingCastle>, f: Fired) {
    h.plan().ask(Choose { owner: f.player });
}

modes!(
    pub(crate) enum Land {
        Duchy,
        Estates,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<SprawlingCastle> for Choose {
    type Answer = Land;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, SprawlingCastle>, a: Land) {
        let (card, n) = match a {
            Land::Duchy => (id::DUCHY, 1),
            Land::Estates => (id::ESTATE, 3),
        };
        let Some(card) = h.state().slot_of(card) else { return };
        let mut p = h.plan();
        for _ in 0..n {
            p.gain(self.owner, card, GainTo::Discard);
        }
    }
}

frames!(SprawlingCastle => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Empires p.7: a Duchy, or three Estates, as many as there are; an empty pile can be named.
    #[test]
    fn a_duchy_or_three_estates_when_gained() {
        for (answer, estates, want) in [(0, 8, (1, 0)), (1, 8, (0, 3)), (1, 2, (0, 2)), (1, 0, (0, 0))] {
            let mut g = Game::new(&["Humble Castle"]);
            g.arrange(P0, &[id::GOLD; 3], &[], &[], &[]);
            for c in [id::HUMBLE_CASTLE, id::CRUMBLING_CASTLE, id::SMALL_CASTLE, id::HAUNTED_CASTLE, id::OPULENT_CASTLE]
            {
                g.drain(c, 1);
            }
            g.drain(id::ESTATE, g.count(Loc::Supply, id::ESTATE) - estates);
            g.buy_phase(P0, &[id::GOLD; 3]);
            g.step(card(id::SPRAWLING_CASTLE));
            g.step(Choice::Mode(answer));
            assert_eq!([id::DUCHY, id::ESTATE].map(|c| g.count(Loc::Discard(P0), c)), [want.0, want.1]);
        }
    }
}
