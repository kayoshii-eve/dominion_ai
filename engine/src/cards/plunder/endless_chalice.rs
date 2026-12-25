use crate::card::prelude::*;

pub(crate) struct EndlessChalice;

impl Behavior for EndlessChalice {
    const ID: CardId = id::ENDLESS_CHALICE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, EndlessChalice>, _me: Me) {}

frames!(EndlessChalice => enum Frame {});
