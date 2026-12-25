use crate::card::prelude::*;

pub(crate) struct Orb;

impl Behavior for Orb {
    const ID: CardId = id::ORB;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Orb>, _me: Me) {}

frames!(Orb => enum Frame {});
