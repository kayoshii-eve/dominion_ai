//! A coin, and a look at the top card of the deck, which may be trashed, discarded or, if it is an
//! Action or a Treasure, played from there. Otherwise it stays (Prosperity-2022 p.4).

use crate::card::prelude::*;

pub(crate) struct CrystalBall;

impl Behavior for CrystalBall {
    const ID: CardId = id::CRYSTAL_BALL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for CrystalBall {}

fn play(h: Hook<'_, CrystalBall>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.add_coins(1);
    p.look_top(owner, 1);
    p.ask(Choose { owner });
}

modes!(
    pub(crate) enum CrystalBallMode {
        Trash,
        Discard,
        Play,
    }
);

/// Stop leaves the card on the deck. The card is read from the deck: the frame names none, so the
/// other player learns nothing from the question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

/// The card looked at, while it lies there.
fn looked_at(s: &State, owner: Player) -> Option<Slot> {
    (s.looked(owner) > 0).then(|| s.known_top(owner, 0)).flatten()
}

impl Decide<CrystalBall> for Choose {
    type Answer = Option<CrystalBallMode>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<CrystalBallMode>) -> bool {
        let card = looked_at(s, self.owner).map(|k| s.types_of(k));
        a.is_none_or(|mode| {
            card.is_some_and(|t| mode != CrystalBallMode::Play || t.has(Types::ACTION) || t.has(Types::TREASURE))
        })
    }

    fn resume(self, h: Hook<'_, CrystalBall>, a: Option<CrystalBallMode>) {
        let owner = self.owner;
        let (Some(mode), Some(card)) = (a, looked_at(h.state(), owner)) else { return };
        let from = Loc::DeckTop(owner, 1);
        let mut p = h.plan();
        match mode {
            CrystalBallMode::Trash => p.trash(owner, card, from),
            CrystalBallMode::Discard => p.discard(owner, card, from),
            CrystalBallMode::Play => p.play(owner, card, from, None, 1),
        };
    }
}

frames!(CrystalBall => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });
