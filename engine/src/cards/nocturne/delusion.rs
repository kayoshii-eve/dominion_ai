//! A receiver holding neither side of Deluded / Envious takes it Deluded side up
//! (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Delusion;

impl Behavior for Delusion {
    const ID: CardId = id::DELUSION;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Delusion>, p: Player) {
    let s = h.state();
    let free = !s.holds_state(p, StateCard::Deluded) && !s.holds_state(p, StateCard::Envious);
    if free {
        h.plan().take_state(p, StateCard::Deluded);
    }
}

frames!(Delusion => enum Frame {});
