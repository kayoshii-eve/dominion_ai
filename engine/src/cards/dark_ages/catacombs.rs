//! Played: the player looks at the top three cards of the deck, then takes them into the hand, or
//! discards them and draws three. Trashed itself, it gains its trasher a cheaper card
//! (Dominion-Rules-DarkAges p.5).

use crate::card::prelude::*;

pub(crate) struct Catacombs;

impl Behavior for Catacombs {
    const ID: CardId = id::CATACOMBS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

const LOOKED: u8 = 3;

fn play(h: Hook<'_, Catacombs>, me: Me) {
    let mut p = h.plan();
    p.look_top(me.owner(), LOOKED);
    p.ask(Choose { owner: me.owner() });
}

fn trashed(h: Hook<'_, Catacombs>, f: Fired) {
    if let Some(this) = f.moved {
        h.plan().ask(GainCheaper { owner: f.player, this });
    }
}

modes!(
    pub(crate) enum Three {
        Take,
        Discard,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Catacombs> for Choose {
    type Answer = Three;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    /// The look shuffled when it had to, so taking the cards never does: with fewer than three on
    /// the deck the discard pile is empty.
    fn resume(self, h: Hook<'_, Catacombs>, a: Three) {
        let there = h.state().size(Loc::Deck(self.owner)).min(LOOKED.into()) as u8;
        let mut p = h.plan();
        match a {
            Three::Take => p.draw(self.owner, there),
            Three::Discard => {
                p.discard_top(self.owner, there);
                p.draw(self.owner, LOOKED)
            }
        };
    }
}

/// Less than the trashed card in every part of the cost, as the costs are now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainCheaper {
    owner: Player,
    this: Slot,
}

impl Decide<Catacombs> for GainCheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).lt(s.cost_of(self.this))
    }

    fn resume(self, h: Hook<'_, Catacombs>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Catacombs => enum Frame {
    ask Choose(Choose),
    ask GainCheaper(GainCheaper),
});
holds!(Choose { owner });
holds!(GainCheaper { owner } cards { this });
