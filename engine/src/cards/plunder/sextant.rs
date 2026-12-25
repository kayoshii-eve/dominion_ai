use crate::card::prelude::*;

pub(crate) struct Sextant;

impl Behavior for Sextant {
    const ID: CardId = id::SEXTANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Sextant>, _me: Me) {}

frames!(Sextant => enum Frame {});
