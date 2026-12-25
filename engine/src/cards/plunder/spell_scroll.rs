use crate::card::prelude::*;

pub(crate) struct SpellScroll;

impl Behavior for SpellScroll {
    const ID: CardId = id::SPELL_SCROLL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, SpellScroll>, _me: Me) {}

frames!(SpellScroll => enum Frame {});
