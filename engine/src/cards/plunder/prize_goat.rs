//! Three coins and a Buy; its player may trash a card of the hand (DomPlunder p.9).

use crate::card::prelude::*;

pub(crate) struct PrizeGoat;

impl Behavior for PrizeGoat {
    const ID: CardId = id::PRIZE_GOAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, PrizeGoat>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.add_buys(1);
    p.ask(MayTrash { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MayTrash {
    owner: Player,
}

impl Decide<PrizeGoat> for MayTrash {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, PrizeGoat>, a: Option<Slot>) {
        let Some(card) = a else { return };
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(PrizeGoat => enum Frame {
    ask MayTrash(MayTrash),
});
holds!(MayTrash { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.9: three coins, a Buy, and a card of the hand to trash, or none.
    #[test]
    fn it_may_trash_a_card() {
        for (c, trashed) in [(card(id::ESTATE), 1), (Choice::Stop, 0)] {
            let mut g = Game::at_treasures(&[], &[id::PRIZE_GOAT, id::ESTATE, id::COPPER], &[id::COPPER; 5]);
            let before = g.count(Loc::Trash, id::ESTATE);
            g.play(id::PRIZE_GOAT);
            g.step(c);
            assert_eq!((g.coins(), g.buys(), g.count(Loc::Trash, id::ESTATE) - before), (3, 2, trashed));
        }
    }
}
