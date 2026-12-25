use crate::card::prelude::*;

pub(crate) struct PrizeGoat;

impl Behavior for PrizeGoat {
    const ID: CardId = id::PRIZE_GOAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, PrizeGoat>, _me: Me) {}

frames!(PrizeGoat => enum Frame {});
