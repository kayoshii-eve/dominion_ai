//! Played: its player draws up to six cards in hand. When its holder gains a card, on any player's
//! turn, it may be shown from hand to trash that card or put it on top of the deck; it stays in
//! hand (Prosperity-2022 p.7).

use crate::card::prelude::*;

pub(crate) struct Watchtower;

impl Behavior for Watchtower {
    const ID: CardId = id::WATCHTOWER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Hand, optional: true, fire: react }];
    /// Showing it once the card has gone would do nothing, so it is not offered (Q-0410).
    const WANTS: Option<WantsFn> = Some(|_, f| f.lies);
}

fn play(h: Hook<'_, Watchtower>, me: Me) {
    let short = 6u16.saturating_sub(h.hand_size(me.owner()));
    if short > 0 {
        h.plan().draw_up(me.owner(), short as u8);
    }
}

fn react(h: Hook<'_, Watchtower>, f: Fired) {
    let Some(tower) = f.card() else { return };
    let mut p = h.plan();
    p.reveal(f.player, tower);
    p.ask(Send { owner: f.player });
}

modes!(
    pub(crate) enum Where {
        Trash,
        DeckTop,
    }
);

/// Where the gained card goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Send {
    owner: Player,
}

impl Decide<Watchtower> for Send {
    type Answer = Where;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Watchtower>, a: Where) {
        h.plan().take_moved(match a {
            Where::Trash => TakeTo::Trash,
            Where::DeckTop => TakeTo::DeckTop,
        });
    }
}

frames!(Watchtower => enum Frame {
    ask Send(Send),
});
holds!(Send { owner });
