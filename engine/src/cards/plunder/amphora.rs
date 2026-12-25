//! A Buy and three coins, this turn or at the start of the next one, chosen at each play
//! (DomPlunder p.9). Chosen for now, nothing keeps it in play past Clean-up.

use crate::card::prelude::*;

pub(crate) struct Amphora;

impl Behavior for Amphora {
    const ID: CardId = id::AMPHORA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Amphora>, me: Me) {
    let lasts = h.lasts();
    h.plan().ask(Choose { me, lasts });
}

modes!(
    pub(crate) enum Time {
        Now,
        NextTurn,
    }
);

/// `lasts`: a play whose later part is lost (`Hook::lasts`) can choose it all the same and gets
/// nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
    lasts: bool,
}

impl Decide<Amphora> for Choose {
    type Answer = Time;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Amphora>, a: Time) {
        match a {
            Time::Now => pay(h),
            Time::NextTurn if self.lasts => h.plan().at_next_turn(self.me, NextTurn),
            Time::NextTurn => {}
        }
    }
}

fn pay(h: Hook<'_, Amphora>) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(3);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Amphora> for NextTurn {
    fn resume(self, h: Hook<'_, Amphora>, _f: Fired) {
        pay(h);
    }
}

frames!(Amphora => enum Frame {
    ask Choose(Choose),
    later NextTurn(NextTurn),
});
holds!(Choose { me, lasts });
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const C: CardId = id::COPPER;

    /// DomPlunder p.9: now, and then it goes at Clean-up; or at the next turn's start, in play until then.
    #[test]
    fn now_or_at_the_next_start() {
        for (mode, now, later) in [(0, (3, 2), (0, 1)), (1, (0, 1), (3, 2))] {
            let mut g = Game::at_treasures(&[], &[id::AMPHORA], &[C; 12]);
            g.play(id::AMPHORA);
            g.step(Choice::Mode(mode));
            assert_eq!((g.coins(), g.buys()), now);
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::AMPHORA), u8::from(mode == 1));
            g.next_turn();
            assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, later.0, later.1));
        }
    }

    /// Each play chooses anew.
    #[test]
    fn three_plays_choose_apart() {
        let mut g = Game::at_treasures(&["King's Cache"], &[id::KINGS_CACHE, id::AMPHORA], &[C; 12]);
        g.play(id::KINGS_CACHE);
        g.step(card(id::AMPHORA));
        [1, 0, 1].into_iter().for_each(|m| g.step(Choice::Mode(m)));
        assert_eq!((g.coins(), g.buys()), (3, 2));
        g.next_turn();
        g.next_turn();
        assert_eq!((g.coins(), g.buys()), (6, 3));
    }
}
