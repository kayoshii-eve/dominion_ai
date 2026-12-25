use crate::card::prelude::*;

pub(crate) struct Hammer;

impl Behavior for Hammer {
    const ID: CardId = id::HAMMER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, Hammer>, _me: Me) {}

frames!(Hammer => enum Frame {});
