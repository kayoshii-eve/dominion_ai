//! Three coins and a Buy, then a look at the top five: any are discarded together and the rest go back
//! in the player's order (DomPlunder p.10), as Cartographer does with four.

use crate::card::prelude::*;

pub(crate) struct Sextant;

impl Behavior for Sextant {
    const ID: CardId = id::SEXTANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Sextant>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.add_buys(1);
    p.look_top(me.owner(), 5);
    p.pick(DiscardLooked { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardLooked {
    owner: Player,
}

impl Selects<Sextant> for DiscardLooked {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let looked = s.size(Loc::DeckTop(self.owner, 5)) as u8;
        SetSpec { from: Loc::DeckTop(self.owner, 5), min: 0, max: looked }
    }

    fn take(self, h: Hook<'_, Sextant>, sel: Selection) -> Spent {
        let looked = h.state().size(Loc::DeckTop(self.owner, 5)) as u8;
        let kept = looked.saturating_sub(sel.len());
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.then(Arrange { owner: self.owner, at: 0, kept });
        spent
    }
}

/// Fixes the kept cards from the top down: position `at` next, among positions `at..kept`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Arrange {
    owner: Player,
    at: u8,
    kept: u8,
}

impl Then<Sextant> for Arrange {
    fn resume(self, h: Hook<'_, Sextant>) {
        if self.at + 1 < self.kept {
            h.plan().ask(Place { owner: self.owner, at: self.at, kept: self.kept });
        }
    }
}

/// Which kind goes at position `at`. One kind left gives one choice, which the engine takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    owner: Player,
    at: u8,
    kept: u8,
}

impl Decide<Sextant> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, self.kept))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        (self.at..self.kept).any(|i| s.known_top(self.owner, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, Sextant>, card: Slot) {
        let mut p = h.plan();
        p.place_known(self.owner, card, self.at, self.kept);
        p.then(Arrange { owner: self.owner, at: self.at + 1, kept: self.kept });
    }
}

frames!(Sextant => enum Frame {
    pick DiscardLooked(DiscardLooked),
    then Arrange(Arrange),
    ask Place(Place),
});
holds!(DiscardLooked { owner });
holds!(Arrange { owner, at, kept });
holds!(Place { owner, at, kept });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.10: of the top five any are discarded, and the rest go back in the chosen order; the
    /// other player learns the number and the top of the discard pile.
    #[test]
    fn five_looked_at_some_discarded_the_rest_in_order() {
        let top = [id::ESTATE, id::GOLD, id::ESTATE, id::SILVER, id::DUCHY];
        let mut g = Game::loots(&[], &[]);
        g.arrange(P0, &[id::SEXTANT], &top, &[id::COPPER; 3], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.play(id::SEXTANT);
        assert_eq!((g.coins(), g.buys(), g.known(P0, Loc::Deck(P0))), (3, 2, 5));
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        [id::SILVER, id::DUCHY].into_iter().for_each(|c| g.step(card(c)));
        let order = [0, 1, 2].map(|i| g.s.known_top(P0, i).map(|k| g.s.id(k)));
        assert_eq!(order, [Some(id::SILVER), Some(id::DUCHY), Some(id::GOLD)]);
        assert_eq!((g.size(Loc::Discard(P0)), g.known(P1, Loc::Deck(P0))), (2, 0));
    }
}
