//! The receiver may choose to discard three cards from hand; only a discard of three gains a
//! Gold. With fewer in hand, choosing it discards the whole hand and gains nothing
//! (Dominion-Nocturne-Rules p.11).

use crate::card::prelude::*;

pub(crate) struct TheSkysGift;

impl Behavior for TheSkysGift {
    const ID: CardId = id::THE_SKYS_GIFT;
    const RECEIVE: Option<ReceiveFn<Self>> = Some(receive);
}

fn receive(h: Hook<'_, TheSkysGift>, p: Player) {
    h.plan().ask(Offer { owner: p });
}

modes!(
    pub(crate) enum Accept {
        DiscardThree,
    }
);

/// Stop declines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    owner: Player,
}

impl Decide<TheSkysGift> for Offer {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, TheSkysGift>, a: Option<Accept>) {
        match a {
            Some(Accept::DiscardThree) => h.plan().pick(DiscardThree { owner: self.owner }),
            None => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardThree {
    owner: Player,
}

impl Selects<TheSkysGift> for DiscardThree {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(3) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    /// The size is known before the discard runs; the Gold is read before planning.
    fn take(self, h: Hook<'_, TheSkysGift>, sel: Selection) -> Spent {
        let gold = h.state().slot_of(id::GOLD).filter(|_| sel.len() == 3);
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        if let Some(gold) = gold {
            p.gain(self.owner, gold, GainTo::Discard);
        }
        spent
    }
}

frames!(TheSkysGift => enum Frame {
    ask Offer(Offer),
    pick DiscardThree(DiscardThree),
});
holds!(Offer { owner });
holds!(DiscardThree { owner });
