//! The player trashes between zero and four cards from hand, picked as one set.

use crate::card::prelude::*;

pub(crate) struct Chapel;

impl Behavior for Chapel {
    const ID: CardId = id::CHAPEL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Chapel>, me: Me) {
    h.plan().pick(Trash { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    owner: Player,
}

impl Selects<Chapel> for Trash {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: 4 }
    }

    fn take(self, h: Hook<'_, Chapel>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(Chapel => enum Frame {
    pick Trash(Trash),
});
holds!(Trash { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn chapel_in_hand(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Chapel"]);
        g.arrange(P0, hand, &[id::GOLD], &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion2nd p.12: up to four cards from hand go to the trash together; the fourth pick
    /// completes the set.
    #[test]
    fn chapel_trashes_up_to_four_picked_cards_at_once() {
        let mut g = chapel_in_hand(&[id::CHAPEL, id::COPPER, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE]);
        let trash = [id::COPPER, id::ESTATE].map(|c| g.count(Loc::Trash, c));
        g.play(id::CHAPEL);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::CHAPEL), 0)));
        for _ in 0..3 {
            g.step(card(id::COPPER));
        }
        assert_eq!(g.count(Loc::Trash, id::COPPER), trash[0], "nothing moves until the set is complete");
        assert_eq!(offered(&g.legal()), [None, Some("Estate")]);
        g.step(card(id::ESTATE));
        assert_eq!([id::COPPER, id::ESTATE].map(|c| g.count(Loc::Trash, c)), [trash[0] + 3, trash[1] + 1]);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::ESTATE)), (1, 1), "no fifth card");
    }

    /// Dominion2nd p.12: the Chapel itself is not in hand, so it is not offered; Stop trashes
    /// none; a card not in hand and a mode are refused. The trash is public, so both players see
    /// what went there (p.8).
    #[test]
    fn chapel_offers_stop_and_the_hand_but_not_itself() {
        let mut g = chapel_in_hand(&[id::CHAPEL, id::CHAPEL, id::SILVER]);
        g.play(id::CHAPEL);
        assert_eq!(offered(&g.legal()), [None, Some("Silver"), Some("Chapel")], "the other Chapel in hand");
        for c in [card(id::GOLD), card(id::ESTATE), Choice::Mode(0)] {
            g.refused(c);
        }
        let mut none = g;
        none.step(Choice::Stop);
        assert_eq!(none.size(Loc::Hand(P0)), 2);
        let before = g.count(Loc::Trash, id::SILVER);
        g.step(card(id::SILVER));
        g.step(Choice::Stop);
        assert_eq!(g.count(Loc::Trash, id::SILVER), before + 1);
        assert_eq!((g.seen(P1, Loc::Trash, id::SILVER), g.seen(P0, Loc::Trash, id::SILVER)), (before + 1, before + 1));
    }

    /// With nothing else in hand the pick has Stop only, which the engine takes.
    #[test]
    fn chapel_with_an_empty_hand_trashes_nothing() {
        let mut g = chapel_in_hand(&[id::CHAPEL]);
        let trash = g.size(Loc::Trash);
        g.play(id::CHAPEL);
        assert_eq!(g.size(Loc::Trash), trash);
        assert!(g.past_actions());
    }
}
