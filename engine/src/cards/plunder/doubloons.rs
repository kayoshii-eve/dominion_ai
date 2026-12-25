use crate::card::prelude::*;

pub(crate) struct Doubloons;

impl Behavior for Doubloons {
    const ID: CardId = id::DOUBLOONS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Doubloons>, _me: Me) {}

frames!(Doubloons => enum Frame {});
