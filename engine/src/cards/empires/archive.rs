use crate::card::prelude::*;

pub(crate) struct Archive;

impl Behavior for Archive {
    const ID: CardId = id::ARCHIVE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The three cards come one at a time, so a reshuffle in the middle leaves the ones already set
/// aside out of the new deck (Empires p.7).
fn play(h: Hook<'_, Archive>, me: Me) {
    let lasts = h.lasts();
    let group = h.state().free_group(me.owner());
    let mut p = h.plan();
    p.add_actions(1);
    for _ in 0..3 {
        p.set_aside_top(group);
    }
    p.then(First { me, lasts, group });
}

/// One card goes to hand at once; the rest of the group waits, one for each turn (Empires p.7).
/// With one card or none set aside nothing waits, and the Archive goes at this turn's Clean-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct First {
    me: Me,
    lasts: bool,
    group: Group,
}

impl Then<Archive> for First {
    fn resume(self, h: Hook<'_, Archive>) {
        let held = h.state().size(Loc::Waiting(self.group));
        if held == 0 {
            return;
        }
        let mut p = h.plan();
        p.ask(Take { group: self.group });
        if held > 1 {
            if self.lasts {
                p.at_next_turn(self.me, NextTurn { group: self.group });
            } else {
                p.strand_group(self.group);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn {
    group: Group,
}

impl Later<Archive> for NextTurn {
    fn resume(self, h: Hook<'_, Archive>, _f: Fired) {
        let more = h.state().size(Loc::Waiting(self.group)) > 1;
        let mut p = h.plan();
        if more {
            p.again_next_turn();
        }
        p.ask(Take { group: self.group });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Take {
    group: Group,
}

impl Decide<Archive> for Take {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.group.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Waiting(self.group))
    }

    fn resume(self, h: Hook<'_, Archive>, card: Slot) {
        h.plan().return_to_hand(self.group, card);
    }
}

frames!(Archive => enum Frame {
    then First(First),
    later NextTurn(NextTurn),
    ask Take(Take),
});
holds!(First { me, lasts, group });
holds!(NextTurn { group });
holds!(Take { group });
