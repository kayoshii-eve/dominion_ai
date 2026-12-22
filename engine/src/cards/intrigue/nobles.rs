//! Three cards or two Actions. Worth two points.

use crate::card::prelude::*;

pub(crate) struct Nobles;

impl Behavior for Nobles {
    const ID: CardId = id::NOBLES;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    2
}

fn play(h: Hook<'_, Nobles>, me: Me) {
    h.plan().ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum NoblesMode {
        Cards,
        Actions,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Nobles> for Choose {
    type Answer = NoblesMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Nobles>, mode: NoblesMode) {
        let mut p = h.plan();
        match mode {
            NoblesMode::Cards => p.draw(self.owner, 3),
            NoblesMode::Actions => p.add_actions(2),
        };
    }
}

frames!(Nobles => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn chosen(mode: u8) -> Game {
        let mut g = Game::new(&["Nobles"]);
        g.arrange(P0, &[id::NOBLES], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::NOBLES);
        g.step(Choice::Mode(mode));
        g
    }

    /// Cards or Actions, and two points.
    #[test]
    fn cards_or_actions() {
        let g = chosen(0);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 0));
        assert_eq!(super::score(&g.s, P0), 2);
        let g = chosen(1);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 2));
    }
}
