use crate::card::prelude::*;

pub(crate) struct Greed;

impl Behavior for Greed {
    const ID: CardId = id::GREED;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Greed>, p: Player) {
    if let Some(copper) = h.state().slot_of(id::COPPER) {
        h.plan().gain(p, copper, GainTo::DeckTop);
    }
}

frames!(Greed => enum Frame {});
