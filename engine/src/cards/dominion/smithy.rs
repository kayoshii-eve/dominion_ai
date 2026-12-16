use crate::card::prelude::*;

pub(crate) struct Smithy;

impl Behavior for Smithy {
    const ID: CardId = id::SMITHY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Smithy>, me: Me) {
    h.plan().draw(me.owner(), 3);
}

frames!(Smithy => enum Frame {});
