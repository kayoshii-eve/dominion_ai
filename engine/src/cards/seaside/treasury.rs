//! Discarded from play, it may go onto the deck, unless its player gained a Victory card in a Buy
//! phase of the turn (`docs/rules/cards/seaside.md`, Treasury).

use crate::card::prelude::*;

pub(crate) struct Treasury;

impl Behavior for Treasury {
    const ID: CardId = id::TREASURY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::LeavesPlay, live: Live::Moved, optional: true, fire: leaves }];
    const WANTS: Option<WantsFn> = Some(|s, f| f.lies && !s.turn_has(Flag::VictoryGained));
}

fn play(h: Hook<'_, Treasury>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
}

fn leaves(h: Hook<'_, Treasury>, _f: Fired) {
    h.plan().take_moved(TakeTo::DeckTop);
}

frames!(Treasury => enum Frame {});
