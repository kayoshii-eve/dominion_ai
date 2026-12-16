use crate::card::prelude::*;

pub(crate) struct TheSeasGift;

impl Behavior for TheSeasGift {
    const ID: CardId = id::THE_SEAS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheSeasGift>, p: Player) {
    h.plan().draw(p, 1);
}

frames!(TheSeasGift => enum Frame {});
