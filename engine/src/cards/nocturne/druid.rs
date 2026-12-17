//! One more Buy; the player picks one of the three Boons dealt face up for Druid at setup and
//! receives it. The Boon stays with Druid afterwards, even one that is normally kept until
//! Clean-up (Dominion-Nocturne-Rules p.3, p.6).

use crate::card::prelude::*;

pub(crate) struct Druid;

impl Behavior for Druid {
    const ID: CardId = id::DRUID;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// The Swamp's Gift, one possible Druid Boon, gains from this pile.
    const COMPANIONS: &'static [Companion] = &[Companion::Pile(id::WILL_O_WISP)];
}

fn play(h: Hook<'_, Druid>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.ask(ChooseBoon { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ChooseBoon {
    owner: Player,
}

impl Decide<Druid> for ChooseBoon {
    type Answer = Boon;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Druid>, boon: Boon) {
        h.plan().receive_druid_boon(self.owner, boon);
    }
}

frames!(Druid => enum Frame {
    ask ChooseBoon(ChooseBoon),
});
holds!(ChooseBoon { owner });
