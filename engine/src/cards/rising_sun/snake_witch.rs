//! A card and an Action. With no two cards of the hand alike, the hand may be revealed to return
//! this to its pile, and then the other player gains a Curse (`docs/rules/cards/rising_sun.md`,
//! Snake Witch). Offered only while this can go back.

use crate::card::prelude::*;

pub(crate) struct SnakeWitch;

impl Behavior for SnakeWitch {
    const ID: CardId = id::SNAKE_WITCH;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SnakeWitch>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.then(Look { me });
}

/// Assumption (Q-0520): the hand is not offered to be shown when this cannot go back.
fn may_return(s: &State, me: Me) -> bool {
    let hand = Loc::Hand(me.owner());
    u16::from(s.names(hand)) == s.size(hand) && s.can_return(me)
}

modes!(
    pub(crate) enum Accept {
        Return,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Look {
    me: Me,
}

impl Then<SnakeWitch> for Look {
    fn resume(self, h: Hook<'_, SnakeWitch>) {
        if may_return(h.state(), self.me) {
            h.plan().ask(Reveal { me: self.me });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Reveal {
    me: Me,
}

impl Decide<SnakeWitch> for Reveal {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    /// Also in the answer: another player's sample of this question may hold a hand with a name
    /// twice (`State::observe`).
    fn allows(&self, s: &State, a: Option<Accept>) -> bool {
        a.is_none() || may_return(s, self.me)
    }

    /// The other player's immunity is read before the card leaves play, which forgets it.
    fn resume(self, h: Hook<'_, SnakeWitch>, a: Option<Accept>) {
        if a.is_none() {
            return;
        }
        let owner = self.me.owner();
        let hit = !h.state().unaffected(self.me, owner.other());
        let curse = h.state().slot_of(id::CURSE).filter(|_| hit);
        let mut p = h.plan();
        p.reveal_hand(owner);
        p.to_pile(self.me);
        if let Some(curse) = curse {
            p.gain(owner.other(), curse, GainTo::Discard);
        }
    }
}

frames!(SnakeWitch => enum Frame {
    then Look(Look),
    ask Reveal(Reveal),
});
holds!(Look { me });
holds!(Reveal { me });
