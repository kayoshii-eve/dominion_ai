//! Played: one coin, then onto the Tavern mat. Right after one of its owner's Actions has
//! resolved, in play still or not, it may be called for two more Actions
//! (Dominion-Adventures-Rules p.11).

use crate::card::prelude::*;

pub(crate) struct CoinOfTheRealm;

impl Behavior for CoinOfTheRealm {
    const ID: CardId = id::COIN_OF_THE_REALM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// "Play all Treasures" would take it out of the deck unasked.
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::ActionResolved, live: Live::Tavern, optional: true, fire: call }];
}

fn play(h: Hook<'_, CoinOfTheRealm>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.to_tavern(me);
}

fn call(h: Hook<'_, CoinOfTheRealm>, _f: Fired) {
    h.plan().add_actions(2);
}

frames!(CoinOfTheRealm => enum Frame {});
