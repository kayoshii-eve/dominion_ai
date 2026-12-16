use crate::card::prelude::*;

pub(crate) struct Caravan;

impl Behavior for Caravan {
    const ID: CardId = id::CARAVAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Each play registers its own next-turn half, hosted by `me`'s host: this Caravan, or the Band
/// of Misfits that played it from the Supply. A Throne Room that played it is in its `keeps`.
/// Two plays register the same value, which the engine keeps as one entry with a count of two.
fn play(h: Hook<'_, Caravan>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Caravan's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Caravan> for NextTurn {
    fn resume(self, h: Hook<'_, Caravan>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

frames!(Caravan => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});
