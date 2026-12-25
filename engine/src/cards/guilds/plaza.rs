//! A card and two Actions; then a Treasure may be discarded for a Coffers
//! (CornucopiaGuilds-2024 p.7).

use crate::card::prelude::*;

pub(crate) struct Plaza;

impl Behavior for Plaza {
    const ID: CardId = id::PLAZA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Plaza>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.ask(MayDiscard { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MayDiscard {
    owner: Player,
}

impl Decide<Plaza> for MayDiscard {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, Plaza>, a: Option<Slot>) {
        if let Some(card) = a {
            let mut p = h.plan();
            p.discard(self.owner, card, Loc::Hand(self.owner));
            p.add_coffers(self.owner, 1);
        }
    }
}

frames!(Plaza => enum Frame {
    ask MayDiscard(MayDiscard),
});
holds!(MayDiscard { owner });
