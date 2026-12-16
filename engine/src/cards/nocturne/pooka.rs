//! Optionally the player puts a Treasure in hand, not a Cursed Gold, into the trash; if so, four
//! cards. Each player starts with a Cursed Gold in place of a Copper
//! (Dominion-Nocturne-Rules p.2, p.7).

use crate::card::prelude::*;

pub(crate) struct Pooka;

impl Behavior for Pooka {
    const ID: CardId = id::POOKA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = &[Companion::Heirloom(id::CURSED_GOLD)];
}

fn play(h: Hook<'_, Pooka>, me: Me) {
    h.plan().ask(TrashTreasure { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashTreasure {
    owner: Player,
}

impl Decide<Pooka> for TrashTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| {
            s.types_of(c, Whose::Player(self.owner)).has(Types::TREASURE) && s.id(c) != id::CURSED_GOLD
        })
    }

    fn resume(self, h: Hook<'_, Pooka>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.draw(self.owner, 4);
    }
}

frames!(Pooka => enum Frame {
    ask TrashTreasure(TrashTreasure),
});
holds!(TrashTreasure { owner });
