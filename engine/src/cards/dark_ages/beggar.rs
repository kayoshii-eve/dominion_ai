//! Played: three Coppers into the hand. When another player plays an Attack, it may be discarded
//! from hand for two Silvers, the first onto the deck (Dominion-Rules-DarkAges p.5). It does not
//! stop the Attack.

use crate::card::prelude::*;

pub(crate) struct Beggar;

impl Behavior for Beggar {
    const ID: CardId = id::BEGGAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::AttackPlayed, live: Live::HandDiscard, optional: true, fire: react }];
}

fn play(h: Hook<'_, Beggar>, me: Me) {
    let Some(copper) = h.state().slot_of(id::COPPER) else { return };
    let mut p = h.plan();
    for _ in 0..3 {
        p.gain(me.owner(), copper, GainTo::Hand);
    }
}

/// Runs over the discard of this card, which the window makes (`Live::HandDiscard`). A last
/// Silver goes onto the deck.
fn react(h: Hook<'_, Beggar>, f: Fired) {
    let Some(silver) = h.state().slot_of(id::SILVER) else { return };
    let mut p = h.plan();
    p.gain(f.player, silver, GainTo::DeckTop);
    p.gain(f.player, silver, GainTo::Discard);
}

frames!(Beggar => enum Frame {});
