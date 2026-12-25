//! Two coins; the next time its player plays a card this turn, they may first gain a copy of it from
//! the Supply (Dominion-Menagerie-Rules p.9). That play uses it up, a copy gained or not.

use crate::card::prelude::*;

pub(crate) struct Kiln;

impl Behavior for Kiln {
    const ID: CardId = id::KILN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Kiln>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.next_time_this_turn(me.owner(), When::Played, NextPlay);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextPlay;

impl Later<Kiln> for NextPlay {
    fn resume(self, h: Hook<'_, Kiln>, f: Fired) {
        if let Some(play) = f.play.filter(|play| h.state().in_supply(play.card())) {
            h.plan().ask(GainCopy { owner: f.player, copy: play.card() });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainCopy {
    owner: Player,
    /// The kind of the card being played.
    copy: Slot,
}

impl Decide<Kiln> for GainCopy {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, _s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.copy)
    }

    fn resume(self, h: Hook<'_, Kiln>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().gain(self.owner, card, GainTo::Discard);
        }
    }
}

frames!(Kiln => enum Frame {
    each NextPlay(NextPlay),
    ask GainCopy(GainCopy),
});
holds!(NextPlay {});
holds!(GainCopy { owner } cards { copy });
