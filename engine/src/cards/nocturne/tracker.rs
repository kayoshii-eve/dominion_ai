//! A coin and the next Boon; for the rest of the turn its player may put a card they gain onto
//! their deck, the Boon's gain among them (Dominion-Nocturne-Rules p.8, and the 2022 wording).

use crate::card::prelude::*;
use crate::cards::menagerie::way_of_the_seal::may_deck;

pub(crate) struct Tracker;

impl Behavior for Tracker {
    const ID: CardId = id::TRACKER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// The Swamp's Gift gains from the Will-o'-Wisp pile.
    const COMPANIONS: &'static [Companion] = &[Companion::Heirloom(id::POUCH), Companion::Pile(id::WILL_O_WISP)];
}

/// A hook's registration enters the table before its steps run, so it hears the Boon's gain.
fn play(h: Hook<'_, Tracker>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.each_time(me.owner(), When::Gain, Gained);
    p.receive_boon(me.owner());
}

may_deck!(Tracker);

frames!(Tracker => enum Frame {
    each Gained(Gained),
    ask Put(Put),
});
