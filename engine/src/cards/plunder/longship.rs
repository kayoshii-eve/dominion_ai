use crate::card::prelude::*;

pub(crate) struct Longship;

impl Behavior for Longship {
    const ID: CardId = id::LONGSHIP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Longship>, me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Longship's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Longship> for NextTurn {
    fn resume(self, h: Hook<'_, Longship>, f: Fired) {
        h.plan().draw(f.player, 2);
    }
}

frames!(Longship => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Longship", "Throne Room", "Royal Carriage", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// PL p.5: two Actions now, two cards at the start of the next turn.
    #[test]
    fn gives_two_actions_and_two_cards_next_turn() {
        let mut g = ready(&[id::LONGSHIP], &[id::COPPER; 20]);
        g.play(id::LONGSHIP);
        assert_eq!((g.actions(), g.pending()), (2, 1));
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::LONGSHIP)), (P0, 7, 1));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::LONGSHIP), 1);
    }

    /// Under Throne Room and replayed by Royal Carriage, four cards, and they stay with it.
    #[test]
    fn under_throne_room_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::LONGSHIP], &[id::COPPER; 20]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::LONGSHIP));
        g.next_turn();
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 9);
        assert_eq!([id::THRONE_ROOM, id::LONGSHIP].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::LONGSHIP], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g.play(id::LONGSHIP);
        g.step(card(id::ROYAL_CARRIAGE));
        g.next_turn();
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 9);
        assert_eq!([id::ROYAL_CARRIAGE, id::LONGSHIP].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
    }

    /// In a possessed turn it serves the possessed player's next own turn; the next turn's draw
    /// shuffles and is hidden from the other player.
    #[test]
    fn played_in_a_possessed_turn_and_the_draw_is_hidden() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 12]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::LONGSHIP], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g.play(id::LONGSHIP);
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P1))), (P1, 7));

        // The two deck cards at the place the next turn's effect draws from, and far below it.
        let [mut a, mut b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = [id::COPPER; 12];
            (top[5], top[11]) = (x, y);
            g.arrange(P0, &[id::LONGSHIP], &top, &[], &[]);
            g.action_phase();
        });
        let mut choose = playing(&[id::LONGSHIP]);
        while a.turn().2 < 3 {
            assert!(a.s.observe(P1) == b.s.observe(P1), "turn {}", a.turn().2);
            let c = choose(&a);
            a.step(c);
            b.step(c);
        }
        assert_ne!(a.count(Loc::Hand(P0), id::GOLD), b.count(Loc::Hand(P0), id::GOLD));
        assert!(a.s.observe(P1) == b.s.observe(P1));
    }
}
