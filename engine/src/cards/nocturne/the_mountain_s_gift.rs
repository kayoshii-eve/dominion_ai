use crate::card::prelude::*;

pub(crate) struct TheMountainsGift;

impl Behavior for TheMountainsGift {
    const ID: CardId = id::THE_MOUNTAINS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheMountainsGift>, p: Player) {
    if let Some(silver) = h.state().slot_of(id::SILVER) {
        h.plan().gain(p, silver, GainTo::Discard);
    }
}

frames!(TheMountainsGift => enum Frame {});
