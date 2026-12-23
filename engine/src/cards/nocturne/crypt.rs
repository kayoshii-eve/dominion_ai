use crate::card::prelude::*;

pub(crate) struct Crypt;

impl Behavior for Crypt {
    const ID: CardId = id::CRYPT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Crypt>, me: Me) {
    h.plan().pick(Hide { me });
}

/// Any number of the non-Duration Treasures in play, none included (the 2022 errata). With none,
/// nothing waits and the Crypt goes at this turn's Clean-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hide {
    me: Me,
}

impl Selects<Crypt> for Hide {
    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn set(&self, s: &State) -> SetSpec {
        let max = s.size(Loc::InPlay(self.me.owner())).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::InPlay(self.me.owner()), min: 0, max }
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let types = s.types_of(card);
        types.has(Types::TREASURE) && !types.has(Types::DURATION)
    }

    fn take(self, h: Hook<'_, Crypt>, sel: Selection) -> Spent {
        let group = h.state().free_group(self.me.owner());
        let any = sel.len() > 0;
        let mut p = h.plan();
        let spent = p.set_aside_selected(group, sel);
        if any {
            p.at_next_turn(self.me, NextTurn { group });
        }
        spent
    }
}

/// One card to hand at the start of each of its owner's turns while any is left.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn {
    group: Group,
}

impl Later<Crypt> for NextTurn {
    fn resume(self, h: Hook<'_, Crypt>, _f: Fired) {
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

impl Decide<Crypt> for Take {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.group.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Waiting(self.group))
    }

    fn resume(self, h: Hook<'_, Crypt>, card: Slot) {
        h.plan().return_to_hand(self.group, card);
    }
}

frames!(Crypt => enum Frame {
    pick Hide(Hide),
    later NextTurn(NextTurn),
    ask Take(Take),
});
holds!(Hide { me });
holds!(NextTurn { group });
holds!(Take { group });
