//! A Prophecy: who takes the last Sun gains an Action card to the hand, at once, and so does each
//! player at the start of their later turns (RisingSun-2024 p.9).

use crate::card::prelude::*;

pub(crate) struct KindEmperor;

impl Behavior for KindEmperor {
    const ID: CardId = id::KIND_EMPEROR;
    const LAST_SUN: Option<SunFn<Self>> = Some(gain);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Table, optional: false, fire }];
    const WANTS: Option<WantsFn> = Some(|s, _| s.any(Loc::Supply, &|k| gainable(s, k)));
}

/// Whatever it costs: a Debt cost is not taken.
fn gainable(s: &State, card: Slot) -> bool {
    s.in_supply(card) && s.types_of(card).has(Types::ACTION)
}

fn gain(h: Hook<'_, KindEmperor>, owner: Player) {
    h.plan().ask(GainAction { owner });
}

fn fire(h: Hook<'_, KindEmperor>, f: Fired) {
    gain(h, f.player);
}

/// Required while a pile offers an Action card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAction {
    owner: Player,
}

impl Decide<KindEmperor> for GainAction {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        gainable(s, card)
    }

    fn resume(self, h: Hook<'_, KindEmperor>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

frames!(KindEmperor => enum Frame {
    ask GainAction(GainAction),
});
holds!(GainAction { owner });
