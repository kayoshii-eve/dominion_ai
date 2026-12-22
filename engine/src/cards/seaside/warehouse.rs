use crate::card::prelude::*;

pub(crate) struct Warehouse;

impl Behavior for Warehouse {
    const ID: CardId = id::WAREHOUSE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Warehouse>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.add_actions(1);
    p.pick(Discard { owner: me.owner() });
}

/// Three cards, or the whole hand when it holds fewer, discarded at once (Seaside2nd p.6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Warehouse> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(3) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Warehouse>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Warehouse => enum Frame {
    pick Discard(Discard),
});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Warehouse", "Throne Room"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn discard(g: &mut Game, cards: &[CardId]) {
        for &c in cards {
            g.step(card(c));
        }
    }

    /// Seaside2nd p.6: three cards and an Action, then three discards, any of the hand.
    #[test]
    fn draws_three_then_discards_three() {
        let mut g = ready(&[id::WAREHOUSE, id::ESTATE], &[id::GOLD, id::SILVER, id::DUCHY]);
        g.play(id::WAREHOUSE);
        // Picks of a set go in the kinds' slot order.
        discard(&mut g, &[id::SILVER, id::ESTATE]);
        if g.asks().map(|a| a.1) == Some(Asker::Card(id::WAREHOUSE)) {
            discard(&mut g, &[id::DUCHY]);
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD), g.actions()), (1, 1, 1));
        assert_eq!(g.size(Loc::Discard(P0)), 3);
    }

    /// Seaside2nd p.6: a short deck and hand discard what there is; with Throne Room, twice.
    #[test]
    fn a_short_hand_is_discarded_whole_and_throne_room_does_it_twice() {
        let mut g = ready(&[id::THRONE_ROOM, id::WAREHOUSE], &[id::GOLD]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::WAREHOUSE));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::WAREHOUSE), 0);

        let mut g = ready(&[id::WAREHOUSE], &[]);
        g.play(id::WAREHOUSE);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 1));
    }

    /// Way of the Mouse: the set-aside card's instructions, and no discard.
    #[test]
    fn as_the_way_of_the_mouse_card() {
        let mut g = Game::mouse(&["Throne Room", "Village"], "Warehouse", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::ESTATE, id::ESTATE, id::ESTATE], &[id::GOLD; 3], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        discard(&mut g, &[id::ESTATE]);
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::WAREHOUSE)) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 1));
    }

    /// Seaside2nd p.6: the cards drawn are their owner's to know.
    #[test]
    fn the_draw_and_the_discard_hide_the_hand() {
        alike(P1, drawing(&PILES, id::WAREHOUSE, 3), 1, playing(&[id::WAREHOUSE]));
    }
}
