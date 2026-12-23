use crate::card::prelude::*;

pub(crate) struct Gear;

impl Behavior for Gear {
    const ID: CardId = id::GEAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Gear>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.pick(SetAside { me, lasts });
}

/// Up to two cards of the hand, those just drawn included (Adventures p.12). With none, nothing
/// waits and the Gear goes at this turn's Clean-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SetAside {
    me: Me,
    lasts: bool,
}

impl Selects<Gear> for SetAside {
    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn set(&self, s: &State) -> SetSpec {
        let max = s.size(Loc::Hand(self.me.owner())).min(2) as u8;
        SetSpec { from: Loc::Hand(self.me.owner()), min: 0, max }
    }

    fn take(self, h: Hook<'_, Gear>, sel: Selection) -> Spent {
        let group = h.state().free_group(self.me.owner());
        let any = sel.len() > 0;
        let mut p = h.plan();
        let spent = p.set_aside_selected(group, sel);
        if any {
            if self.lasts {
                p.at_next_turn(self.me, NextTurn { group });
            } else {
                p.strand_group(group);
            }
        }
        spent
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn {
    group: Group,
}

impl Later<Gear> for NextTurn {
    fn resume(self, h: Hook<'_, Gear>, _f: Fired) {
        h.plan().return_group(self.group);
    }
}

frames!(Gear => enum Frame {
    pick SetAside(SetAside),
    later NextTurn(NextTurn),
});
holds!(SetAside { me, lasts });
holds!(NextTurn { group });
