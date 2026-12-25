use crate::card::prelude::*;

pub(crate) struct Figurehead;

impl Behavior for Figurehead {
    const ID: CardId = id::FIGUREHEAD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Figurehead>, _me: Me) {}

frames!(Figurehead => enum Frame {});
