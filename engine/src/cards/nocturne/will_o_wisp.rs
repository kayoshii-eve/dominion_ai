//! One card and one more Action. Then the top deck card is shown to both players; it goes to
//! the hand when it costs two coins or less, and otherwise stays where it is. A cost that
//! includes a Potion or Debt never counts as that cheap (Dominion-Nocturne-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct WillOWisp;

impl Behavior for WillOWisp {
    const ID: CardId = id::WILL_O_WISP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, WillOWisp>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(1);
    p.reveal_in_place(owner, 1).after(Shown { owner });
}

/// Receives the shown card; nothing when deck and discard pile were both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<WillOWisp> for Shown {
    fn resume(self, h: Hook<'_, WillOWisp>, did: Outcome) {
        let cheap = did.card.is_some_and(|c| h.state().cost_of(c).le(Cost::coins(2)));
        if cheap {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(WillOWisp => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });
