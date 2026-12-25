//! Gained, it goes to the hand with an Action, and a Buy phase ends for more of the Action phase
//! (`docs/rules/cards/empires.md`, Villa).

use crate::card::prelude::*;

pub(crate) struct Villa;

impl Behavior for Villa {
    const ID: CardId = id::VILLA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Villa>, _me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.add_buys(1);
    p.add_coins(1);
}

/// The Action and the return come wherever the card has gone meanwhile. An Action gained in the other
/// player's turn has no use there.
fn gained(h: Hook<'_, Villa>, f: Fired) {
    let mine = h.state().turn_player() == f.player;
    let mut p = h.plan();
    p.take_moved(TakeTo::Hand);
    if mine {
        p.add_actions(1);
    }
    p.return_to_action(f.player);
}

frames!(Villa => enum Frame {});
