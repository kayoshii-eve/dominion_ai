use crate::card::prelude::*;

pub(crate) struct Plague;

impl Behavior for Plague {
    const ID: CardId = id::PLAGUE;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Plague>, p: Player) {
    if let Some(curse) = h.state().slot_of(id::CURSE) {
        h.plan().gain(p, curse, GainTo::Hand);
    }
}

frames!(Plague => enum Frame {});
