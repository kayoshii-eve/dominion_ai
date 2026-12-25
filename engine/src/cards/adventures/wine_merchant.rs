//! Goes to the Tavern mat, and at the end of a Buy phase with two coins left may be discarded from
//! there (`docs/rules/cards/adventures.md`, Wine Merchant).

use crate::card::prelude::*;

pub(crate) struct WineMerchant;

impl Behavior for WineMerchant {
    const ID: CardId = id::WINE_MERCHANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::BuyPhaseEnd, live: Live::TavernDiscard, optional: true, fire: discarded }];
    /// The coins are looked at and not spent, so the same two do for every copy.
    const WANTS: Option<WantsFn> = Some(|s, _| s.coins() >= 2);
}

fn play(h: Hook<'_, WineMerchant>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(4);
    p.to_tavern(me);
}

/// The discard is all of it.
fn discarded(_h: Hook<'_, WineMerchant>, _f: Fired) {}

frames!(WineMerchant => enum Frame {});
