//! An Action or Treasure of the hand may be played. Once it has resolved, it is played again,
//! wherever it is by then, or a copy of it is gained from the Supply (Allies-2023 p.6).

use crate::card::prelude::*;

pub(crate) struct Specialist;

impl Behavior for Specialist {
    const ID: CardId = id::SPECIALIST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Specialist {}

fn play(h: Hook<'_, Specialist>, me: Me) {
    h.plan().ask(Choose { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Specialist> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.map(|card| s.types_of(card)).is_none_or(|t| t.has(Types::ACTION) || t.has(Types::TREASURE))
    }

    /// One play, which this card does not stay for: only the second one makes it stay.
    fn resume(self, h: Hook<'_, Specialist>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), None, 1).after(Played { me: self.me });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Played {
    me: Me,
}

impl After<Specialist> for Played {
    fn resume(self, h: Hook<'_, Specialist>, o: Outcome) {
        if let Some(play) = o.play {
            h.plan().ask(AgainOrCopy { me: self.me, play });
        }
    }
}

modes!(
    pub(crate) enum SpecialistMode {
        Again,
        Copy,
    }
);

/// Both can be chosen whatever is left in the Supply (Allies-2023 p.6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AgainOrCopy {
    me: Me,
    play: PlayId,
}

impl Decide<Specialist> for AgainOrCopy {
    type Answer = SpecialistMode;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Specialist>, mode: SpecialistMode) {
        let card = self.play.card();
        let there = h.state().in_supply(card);
        let mut p = h.plan();
        match mode {
            SpecialistMode::Again => {
                p.replay(self.play, Some(self.me));
            }
            SpecialistMode::Copy if there => {
                p.gain(self.me.owner(), card, GainTo::Discard);
            }
            SpecialistMode::Copy => {}
        }
    }
}

frames!(Specialist => enum Frame {
    ask Choose(Choose),
    after Played(Played),
    ask AgainOrCopy(AgainOrCopy),
});
holds!(Choose { me });
holds!(Played { me });
holds!(AgainOrCopy { me, play });
