//! Optionally a Copper in hand goes to the trash; only then three coins (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Moneylender;

impl Behavior for Moneylender {
    const ID: CardId = id::MONEYLENDER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Moneylender>, me: Me) {
    h.plan().ask(TrashCopper { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashCopper {
    owner: Player,
}

impl Decide<Moneylender> for TrashCopper {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.id(c) == id::COPPER)
    }

    /// The Copper was picked from hand just now, so the trash cannot miss.
    fn resume(self, h: Hook<'_, Moneylender>, a: Option<Slot>) {
        let Some(copper) = a else { return };
        let mut p = h.plan();
        p.trash(self.owner, copper, Loc::Hand(self.owner));
        p.add_coins(3);
    }
}

frames!(Moneylender => enum Frame {
    ask TrashCopper(TrashCopper),
});
holds!(TrashCopper { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn moneylender_in_hand(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Moneylender"]);
        g.arrange(P0, hand, &[], &[], &[]);
        g.action_phase();
        g.play(id::MONEYLENDER);
        g
    }

    /// Dominion2nd p.13: a Copper trashed, then three coins.
    #[test]
    fn moneylender_trashes_a_copper_for_three_coins() {
        let mut g = moneylender_in_hand(&[id::MONEYLENDER, id::COPPER, id::SILVER]);
        let trash = g.count(Loc::Trash, id::COPPER);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::MONEYLENDER), 0)));
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Trash, id::COPPER), g.coins()), (trash + 1, 3));
    }

    /// Dominion2nd p.13: the coins come only when a Copper is trashed. Stop and Copper are
    /// offered; another Treasure is refused.
    #[test]
    fn moneylender_offers_stop_and_copper_only() {
        let mut g = moneylender_in_hand(&[id::MONEYLENDER, id::COPPER, id::SILVER]);
        assert_eq!(offered(&g.legal()), [None, Some("Copper")]);
        for c in [card(id::SILVER), card(id::MONEYLENDER), Choice::Mode(0)] {
            g.refused(c);
        }
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::COPPER)), (0, 1));
    }

    /// No Copper in hand: Stop only, which the engine takes; no coins.
    #[test]
    fn moneylender_without_a_copper_gives_nothing() {
        let g = moneylender_in_hand(&[id::MONEYLENDER, id::SILVER]);
        assert_eq!((g.coins(), g.asks().map(|a| a.1)), (0, Some(Asker::Turn(Phase::Treasure))));
    }
}
