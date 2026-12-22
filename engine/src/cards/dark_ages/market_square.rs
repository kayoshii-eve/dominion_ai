//! Played: one card, one more Action, one more Buy. When a card of its holder's is trashed, on
//! any player's turn, it may be discarded from hand for a Gold (Dominion-Rules-DarkAges p.8).

use crate::card::prelude::*;

pub(crate) struct MarketSquare;

impl Behavior for MarketSquare {
    const ID: CardId = id::MARKET_SQUARE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::HandDiscard, optional: true, fire: react }];
}

fn play(h: Hook<'_, MarketSquare>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_buys(1);
}

/// Runs over the discard of this card, which the window makes (`Live::HandDiscard`).
fn react(h: Hook<'_, MarketSquare>, f: Fired) {
    if let Some(gold) = h.state().slot_of(id::GOLD) {
        h.plan().gain(f.player, gold, GainTo::Discard);
    }
}

frames!(MarketSquare => enum Frame {});
