//! A receiver holding neither side of Deluded / Envious takes it Envious side up
//! (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Envy;

impl Behavior for Envy {
    const ID: CardId = id::ENVY;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Envy>, p: Player) {
    let s = h.state();
    let free = !s.holds_state(p, StateCard::Deluded) && !s.holds_state(p, StateCard::Envious);
    if free {
        h.plan().take_state(p, StateCard::Envious);
    }
}

frames!(Envy => enum Frame {});
