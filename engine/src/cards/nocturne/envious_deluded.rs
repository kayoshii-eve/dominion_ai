//! One State card with two sides. Each side, held at the start of its holder's Buy phase, is
//! returned and sets a rule for that turn: Deluded forbids buying Actions, Envious makes Silver
//! and Gold give one coin each (Dominion-Nocturne-Rules p.10). The start-of-Buy-phase window
//! opens before the first Treasure decision, so the Envious rule reaches every Silver and Gold.

use crate::card::prelude::*;

pub(crate) struct EnviousDeluded;

impl Behavior for EnviousDeluded {
    const ID: CardId = id::ENVIOUS_DELUDED;
    const TRIGGERS: &'static [Trigger<Self>] = &[
        Trigger {
            when: When::BuyPhaseStart,
            live: Live::Held(Held::State(StateCard::Deluded)),
            optional: false,
            fire: deluded,
        },
        Trigger {
            when: When::BuyPhaseStart,
            live: Live::Held(Held::State(StateCard::Envious)),
            optional: false,
            fire: envious,
        },
    ];
}

fn deluded(h: Hook<'_, EnviousDeluded>, f: Fired) {
    let mut p = h.plan();
    p.return_state(f.player, StateCard::Deluded);
    p.set_flag(Flag::NoActionBuys);
}

fn envious(h: Hook<'_, EnviousDeluded>, f: Fired) {
    let mut p = h.plan();
    p.return_state(f.player, StateCard::Envious);
    p.set_flag(Flag::EnviousTreasure);
}

frames!(EnviousDeluded => enum Frame {});
