//! Three coins; at the start of the next turn two cards (DomPlunder p.9).

use crate::card::prelude::*;

pub(crate) struct Figurehead;

impl Behavior for Figurehead {
    const ID: CardId = id::FIGUREHEAD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Figurehead>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Figurehead> for NextTurn {
    fn resume(self, h: Hook<'_, Figurehead>, f: Fired) {
        h.plan().draw(f.player, 2);
    }
}

frames!(Figurehead => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.9: three coins, then two cards at the next turn's start.
    #[test]
    fn two_cards_at_the_next_start() {
        let mut g = Game::at_treasures(&[], &[id::FIGUREHEAD], &[id::COPPER; 12]);
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 3);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::FIGUREHEAD), 1);
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0))), (P0, 7));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::FIGUREHEAD), 1);
    }
}
