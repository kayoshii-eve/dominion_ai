use crate::card::prelude::*;

pub(crate) struct Sword;

impl Behavior for Sword {
    const ID: CardId = id::SWORD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Sword>, _me: Me) {}

frames!(Sword => enum Frame {});
