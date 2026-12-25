use crate::card::prelude::*;

pub(crate) struct Insignia;

impl Behavior for Insignia {
    const ID: CardId = id::INSIGNIA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Insignia>, _me: Me) {}

frames!(Insignia => enum Frame {});
