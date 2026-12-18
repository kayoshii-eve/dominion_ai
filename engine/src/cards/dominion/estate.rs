//! A Victory card. During the turns of a player who bought Inheritance it is also an Action and
//! a Command card (`State::types_of`), and playing it plays the card under the Estate token of
//! the player who played it, which stays set aside; it gains none of that card's types or
//! abilities (`docs/rules/cards/adventures.md`, Inheritance).

use crate::card::prelude::*;
use crate::state::Heir;

pub(crate) struct Estate;

impl Behavior for Estate {
    const ID: CardId = id::ESTATE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
}

/// Its play plays a card.
impl PlaysCards for Estate {}

/// With no card under the token (none qualified when it was bought) the play does nothing. A
/// later unit's tokens on the set-aside card's pile act on that card's play, as for a Supply
/// card Band of Misfits plays (Q-0022): they belong where `Step::PlayAside` plays it.
fn play(h: Hook<'_, Estate>, me: Me) {
    if let Heir::Bought(Some(card)) = h.state().inherited(me.owner()) {
        h.plan().play_aside(me, card);
    }
}

fn score(_s: &State, _p: Player) -> i16 {
    1
}

frames!(Estate => enum Frame {});
