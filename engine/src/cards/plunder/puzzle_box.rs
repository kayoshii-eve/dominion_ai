//! Three coins and a Buy (DomPlunder p.9).
//! Missing, so no game but one of `Kingdom::on_trial` has it: a card of the hand may be set aside face
//! down until the turn ends. That needs a group of waiting cards that comes back in the `TurnEnd` window.

use crate::card::prelude::*;

pub(crate) struct PuzzleBox;

impl Behavior for PuzzleBox {
    const ID: CardId = id::PUZZLE_BOX;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, PuzzleBox>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.add_buys(1);
}

frames!(PuzzleBox => enum Frame {});
