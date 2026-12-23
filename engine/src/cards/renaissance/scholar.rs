//! The whole hand is discarded at once, then seven cards are drawn
//! (`docs/rules/cards/renaissance.md`, Scholar).

use crate::card::prelude::*;

pub(crate) struct Scholar;

impl Behavior for Scholar {
    const ID: CardId = id::SCHOLAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Scholar>, me: Me) {
    let mut p = h.plan();
    p.pick(DiscardHand { owner: me.owner() });
    p.draw(me.owner(), 7);
}

/// Every card of the hand, as one discard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardHand {
    owner: Player,
}

impl Selects<Scholar> for DiscardHand {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Scholar>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Scholar => enum Frame {
    pick DiscardHand(DiscardHand),
});
holds!(DiscardHand { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Scholar", "Throne Room", "Overlord", "Royal Carriage"];
    const DECK: [CardId; 20] = [id::COPPER; 20];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn sizes(g: &Game) -> (u16, u16) {
        (g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)))
    }

    #[test]
    fn discards_the_hand_and_draws_seven() {
        let mut g = ready(&[id::SCHOLAR, id::ESTATE, id::DUCHY, id::SILVER]);
        g.play(id::SCHOLAR);
        assert_eq!(sizes(&g), (7, 3));

        let mut g = ready(&[id::SCHOLAR]);
        g.play(id::SCHOLAR);
        assert_eq!(sizes(&g), (7, 0));
    }

    /// The discard pile is shuffled in the middle of the draw, the discarded hand with it.
    #[test]
    fn the_discarded_hand_is_drawn_again() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::SCHOLAR, id::GOLD], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.play(id::SCHOLAR);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), sizes(&g)), (1, (4, 0)));
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::SCHOLAR, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SCHOLAR));
        assert_eq!(sizes(&g), (7, 8));

        let mut g = ready(&[id::OVERLORD, id::ESTATE]);
        g.play(id::OVERLORD);
        g.step(card(id::SCHOLAR));
        assert_eq!(sizes(&g), (7, 1));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::SCHOLAR, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::SCHOLAR);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(sizes(&g), (7, 8));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Scholar", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::SCHOLAR, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::SCHOLAR);
        assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1))), (7, 1));
    }

    /// The number discarded is public, and the card on top; the rest of the hand is not, and
    /// neither are the seven cards drawn.
    #[test]
    fn what_is_discarded_below_the_top_and_what_is_drawn_stay_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![y; 2];
            top.extend([id::COPPER; 12]);
            g.arrange(P0, &[id::SCHOLAR, x, x, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::SCHOLAR]));
    }
}
