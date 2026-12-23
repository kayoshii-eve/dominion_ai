//! Pixie's Heirloom: a coin, and the player may trash a card from hand
//! (Dominion-Nocturne-Rules p.9).

use crate::card::prelude::*;

pub(crate) struct Goat;

impl Behavior for Goat {
    const ID: CardId = id::GOAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Goat>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.ask(TrashOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Goat> for TrashOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Goat>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().trash(self.owner, card, Loc::Hand(self.owner));
        }
    }
}

frames!(Goat => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    const GOAT: CardId = id::GOAT;

    /// Dominion-Nocturne-Rules p.9: a coin, and a card of the hand trashed if the player likes.
    #[test]
    fn a_coin_and_an_optional_trash() {
        for trash in [true, false] {
            let mut g = with(&["Pixie"], &[GOAT, id::ESTATE]);
            g.until(P0, Phase::Treasure);
            g.play(GOAT);
            assert_eq!(g.legal(), [Choice::Stop, card(id::ESTATE)]);
            let trashed = g.count(Loc::Trash, id::ESTATE);
            g.step(if trash { card(id::ESTATE) } else { Choice::Stop });
            assert_eq!((g.coins(), g.count(Loc::Trash, id::ESTATE) - trashed), (1, u8::from(trash)));
        }
        let mut g = with(&["Pixie"], &[GOAT]);
        g.until(P0, Phase::Treasure);
        let trashed = g.size(Loc::Trash);
        g.play(GOAT);
        g.close(GOAT);
        assert_eq!((g.coins(), g.size(Loc::Trash)), (1, trashed));
    }
}
