//! Three deck cards are turned face up into the open group; its Actions are discarded together
//! and the others are shuffled back into the deck (Dominion-Nocturne-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Famine;

impl Behavior for Famine {
    const ID: CardId = id::FAMINE;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, Famine>, p: Player) {
    let mut plan = h.plan();
    plan.reveal_top(p, 3);
    plan.discard_aside_of(p, Types::ACTION);
    plan.shuffle_aside_into_deck(p);
}

frames!(Famine => enum Frame {});
