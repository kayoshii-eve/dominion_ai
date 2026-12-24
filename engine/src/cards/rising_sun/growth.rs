//! A Prophecy: once it has come true, each Treasure gained brings its gainer a cheaper card, which
//! can be a Treasure in its turn (RisingSun-2024 p.9).

use crate::card::prelude::*;

pub(crate) struct Growth;

impl Behavior for Growth {
    const ID: CardId = id::GROWTH;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Table, optional: false, fire }];
    const WANTS: Option<WantsFn> = Some(wants);
}

fn wants(s: &State, f: &Fired) -> bool {
    let brings = |k: Slot| s.types_of(k).has(Types::TREASURE) && s.any(Loc::Supply, &|c| cheaper(s, c, k));
    f.moved.is_some_and(brings)
}

fn cheaper(s: &State, card: Slot, than: Slot) -> bool {
    s.in_supply(card) && s.cost_of(card).lt(s.cost_of(than))
}

fn fire(h: Hook<'_, Growth>, f: Fired) {
    if let Some(than) = f.moved {
        h.plan().ask(Cheaper { owner: f.player, than });
    }
}

/// Both costs are read when the card is chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cheaper {
    owner: Player,
    than: Slot,
}

impl Decide<Growth> for Cheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        cheaper(s, card, self.than)
    }

    fn resume(self, h: Hook<'_, Growth>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Growth => enum Frame {
    ask Cheaper(Cheaper),
});
holds!(Cheaper { owner } cards { than });
