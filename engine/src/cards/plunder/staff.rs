use crate::card::prelude::*;

pub(crate) struct Staff;

impl Behavior for Staff {
    const ID: CardId = id::STAFF;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Staff>, _me: Me) {}

frames!(Staff => enum Frame {});
