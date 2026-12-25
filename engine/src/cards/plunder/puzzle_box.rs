use crate::card::prelude::*;

pub(crate) struct PuzzleBox;

impl Behavior for PuzzleBox {
    const ID: CardId = id::PUZZLE_BOX;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(_h: Hook<'_, PuzzleBox>, _me: Me) {}

frames!(PuzzleBox => enum Frame {});
