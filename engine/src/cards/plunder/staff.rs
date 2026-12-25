//! Three coins and a Buy; its player may play an Action of the hand, which uses no Action
//! (DomPlunder p.10).

use crate::card::prelude::*;

pub(crate) struct Staff;

impl Behavior for Staff {
    const ID: CardId = id::STAFF;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for Staff {}

fn play(h: Hook<'_, Staff>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.add_buys(1);
    p.ask(PlayOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayOne {
    owner: Player,
}

impl Decide<Staff> for PlayOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Staff>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.owner, card, Loc::Hand(self.owner), None, 1);
        }
    }
}

frames!(Staff => enum Frame {
    ask PlayOne(PlayOne),
});
holds!(PlayOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.10: three coins, a Buy, and an Action of the hand, for no Action, or none.
    #[test]
    fn it_may_play_an_action_of_the_hand() {
        let hand = [id::STAFF, id::SMITHY, id::GOLD];
        let mut g = Game::at_treasures(&["Smithy"], &hand, &[id::COPPER; 8]);
        g.play(id::STAFF);
        assert_eq!((g.coins(), g.buys()), (3, 2));
        assert_eq!(g.legal(), [Choice::Stop, card(id::SMITHY)]);
        let mut none = g;
        none.step(Choice::Stop);
        assert_eq!(none.size(Loc::Hand(P0)), 2);
        g.play(id::SMITHY);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::SMITHY)), (4, 1));
    }
}
