//! One card for the receiver when this turn ends, after the Clean-up draw. Kept in front of
//! the receiver until Clean-up (Dominion-Nocturne-Rules p.3, p.11). The draw is a pending
//! effect of the `TurnEnd` window, named in it by this Boon's card number.

use crate::card::prelude::*;

pub(crate) struct TheRiversGift;

impl Behavior for TheRiversGift {
    const ID: CardId = id::THE_RIVERS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
    const KEEP_UNTIL_CLEANUP: bool = true;
}

fn receive(h: Hook<'_, TheRiversGift>, p: Player) {
    h.plan().this_turn(p, When::TurnEnd, DrawAtEnd);
}

/// `f.player` is the receiver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DrawAtEnd;

impl Later<TheRiversGift> for DrawAtEnd {
    fn resume(self, h: Hook<'_, TheRiversGift>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

frames!(TheRiversGift => enum Frame {
    later DrawAtEnd(DrawAtEnd),
});
holds!(DrawAtEnd {});
