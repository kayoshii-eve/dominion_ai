//! Three coins and a card of the Supply that costs at most four (DomPlunder p.9).

use crate::card::prelude::*;

pub(crate) struct Hammer;

impl Behavior for Hammer {
    const ID: CardId = id::HAMMER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Hammer>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.ask(GainUpTo { owner: me.owner() });
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<Hammer> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Hammer>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Hammer => enum Frame {
    ask GainUpTo(GainUpTo),
});
holds!(GainUpTo { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.9: three coins and a card of at most four, which must be taken; no Loot is one.
    #[test]
    fn a_card_of_up_to_four() {
        let mut g = Game::at_treasures(&["Smithy", "Market"], &[id::HAMMER], &[id::COPPER; 5]);
        g.play(id::HAMMER);
        let offered = [id::SMITHY, id::MARKET, id::SILVER, id::HAMMER, id::JEWELLED_EGG].map(card);
        assert_eq!(offered.map(|c| g.legal().contains(&c)), [true, false, true, false, true]);
        assert!(!g.legal().contains(&Choice::Stop));
        g.step(card(id::SMITHY));
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::SMITHY)), (3, 1));
    }
}
