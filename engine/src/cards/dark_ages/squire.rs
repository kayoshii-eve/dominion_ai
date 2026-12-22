//! Played: one coin, then two Actions, two Buys, or a Silver. Trashed itself, it gains its
//! trasher an Attack card from the Supply, of any cost (Dominion-Rules-DarkAges p.10).

use crate::card::prelude::*;

pub(crate) struct Squire;

impl Behavior for Squire {
    const ID: CardId = id::SQUIRE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn play(h: Hook<'_, Squire>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.ask(Choose { owner: me.owner() });
}

fn trashed(h: Hook<'_, Squire>, f: Fired) {
    h.plan().ask(GainAttack { owner: f.player });
}

modes!(
    pub(crate) enum Boost {
        Actions,
        Buys,
        Silver,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Squire> for Choose {
    type Answer = Boost;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Squire>, a: Boost) {
        let silver = h.state().slot_of(id::SILVER);
        let mut p = h.plan();
        match (a, silver) {
            (Boost::Actions, _) => p.add_actions(2),
            (Boost::Buys, _) => p.add_buys(2),
            (Boost::Silver, Some(silver)) => p.gain(self.owner, silver, GainTo::Discard),
            (Boost::Silver, None) => return,
        };
    }
}

/// Required; with no Attack in the Supply the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAttack {
    owner: Player,
}

impl Decide<Squire> for GainAttack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ATTACK)
    }

    fn resume(self, h: Hook<'_, Squire>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Squire => enum Frame {
    ask Choose(Choose),
    ask GainAttack(GainAttack),
});
holds!(Choose { owner });
holds!(GainAttack { owner });
