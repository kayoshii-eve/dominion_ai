//! The first Misery gives Miserable; a later one turns it into Twice Miserable, which stays as
//! it is after that (Dominion-Nocturne-Rules p.11).

use crate::card::prelude::*;

pub(crate) struct Misery;

impl Behavior for Misery {
    const ID: CardId = id::MISERY;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Misery>, p: Player) {
    let s = h.state();
    if s.holds_state(p, StateCard::TwiceMiserable) {
        return;
    }
    let next = if s.holds_state(p, StateCard::Miserable) { StateCard::TwiceMiserable } else { StateCard::Miserable };
    h.plan().take_state(p, next);
}

frames!(Misery => enum Frame {});
