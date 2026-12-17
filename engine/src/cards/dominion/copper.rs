use crate::card::prelude::*;

pub(crate) struct Copper;

impl Behavior for Copper {
    const ID: CardId = id::COPPER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Copper>, _me: Me) {
    h.plan().add_coins(1);
}

frames!(Copper => enum Frame {});
