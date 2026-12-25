use crate::card::prelude::*;

pub(crate) struct Jewels;

impl Behavior for Jewels {
    const ID: CardId = id::JEWELS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Jewels>, _me: Me) {}

frames!(Jewels => enum Frame {});
