use crate::card::prelude::*;

pub(crate) struct Amphora;

impl Behavior for Amphora {
    const ID: CardId = id::AMPHORA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Amphora>, _me: Me) {}

frames!(Amphora => enum Frame {});
