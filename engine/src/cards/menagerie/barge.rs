//! Three cards and a Buy, now or at the start of the owner's next turn, chosen at each play
//! (Dominion-Menagerie-Rules p.7). Taken now, it is discarded at this turn's Clean-up; put off,
//! it stays in play through the next turn, and with it a card that played it.

use crate::card::prelude::*;

pub(crate) struct Barge;

impl Behavior for Barge {
    const ID: CardId = id::BARGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Barge>, me: Me) {
    h.plan().ask(Timing { me });
}

modes!(
    pub(crate) enum Turn {
        This,
        Next,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Timing {
    me: Me,
}

impl Decide<Barge> for Timing {
    type Answer = Turn;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Barge>, a: Turn) {
        let mut p = h.plan();
        match a {
            Turn::This => {
                p.draw(self.me.owner(), 3);
                p.add_buys(1);
            }
            Turn::Next => p.at_next_turn(self.me, NextTurn),
        }
    }
}

/// `f.player` is the Barge's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Barge> for NextTurn {
    fn resume(self, h: Hook<'_, Barge>, f: Fired) {
        let mut p = h.plan();
        p.draw(f.player, 3);
        p.add_buys(1);
    }
}

frames!(Barge => enum Frame {
    ask Timing(Timing),
    later NextTurn(NextTurn),
});
holds!(Timing { me });
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 7] =
        ["Barge", "Throne Room", "Royal Carriage", "Outpost", "Possession", "Band of Misfits", "Overlord"];
    const BARGE: CardId = id::BARGE;
    const NOW: Choice = Choice::Mode(0);
    const NEXT: Choice = Choice::Mode(1);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 30], &[], &[]);
        g.action_phase();
        g
    }

    fn seen(g: &Game) -> (u16, u8) {
        (g.size(Loc::Hand(P0)), g.buys())
    }

    fn in_play(g: &Game) -> [u8; 2] {
        [BARGE, id::THRONE_ROOM].map(|c| g.count(Loc::InPlay(P0), c))
    }

    /// Menagerie p.7: taken now, nothing waits and it leaves at this Clean-up.
    #[test]
    fn now() {
        let mut g = ready(&[BARGE]);
        g.play(BARGE);
        assert_eq!(g.legal(), [NOW, NEXT]);
        g.step(NOW);
        assert_eq!((seen(&g), g.pending()), ((3, 2), 0));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), BARGE), 0);
    }

    /// Put off, it pays at the start of the next turn and leaves at that turn's Clean-up.
    #[test]
    fn next_turn() {
        let mut g = ready(&[BARGE]);
        g.play(BARGE);
        g.step(NEXT);
        assert_eq!((seen(&g), g.pending()), ((0, 1), 1));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), BARGE), 1);
        g.next_turn();
        assert_eq!((g.turn().0, seen(&g), g.pending()), (P0, (8, 2), 0));
        assert_eq!(g.count(Loc::InPlay(P0), BARGE), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), BARGE), 0);
    }

    /// Menagerie p.7: each play chooses; one put off keeps the Barge and the Throne Room.
    #[test]
    fn under_throne_room() {
        for (first, second, later) in [(NOW, NOW, 0), (NOW, NEXT, 1), (NEXT, NOW, 1), (NEXT, NEXT, 2)] {
            let mut g = ready(&[id::THRONE_ROOM, BARGE]);
            g.play(id::THRONE_ROOM);
            g.step(card(BARGE));
            g.step(first);
            g.step(second);
            assert_eq!(seen(&g), (3 * (2 - later), 3 - later as u8), "{first:?} {second:?}");
            g.next_turn();
            assert_eq!(in_play(&g), [u8::from(later > 0); 2], "{first:?} {second:?}");
            g.next_turn();
            assert_eq!(seen(&g), (5 + 3 * later, 1 + later as u8), "{first:?} {second:?}");
        }
    }

    /// Q-0020: a Throne Room that Band of Misfits plays is not in play, so what its second play
    /// puts off is lost, though the choice is made after the play began.
    #[test]
    fn a_second_play_by_a_throne_room_not_in_play_puts_nothing_off() {
        for (first, second, later) in [(NEXT, NEXT, 1), (NOW, NEXT, 0)] {
            let mut g = ready(&[id::BAND_OF_MISFITS, BARGE]);
            // Throne Room is the one card it can play, so no choice of it is asked.
            g.play(id::BAND_OF_MISFITS);
            g.step(card(BARGE));
            g.step(first);
            g.step(second);
            assert_eq!(g.pending(), later, "{first:?} {second:?}");
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), BARGE), later as u8);
            g.next_turn();
            assert_eq!(g.size(Loc::Hand(P0)), 5 + 3 * later as u16);
        }
    }

    /// Overlord plays it where it lies (Q-0007) and is the card that stays for what it puts off.
    #[test]
    fn where_it_lies_in_the_supply() {
        let mut g = ready(&[id::OVERLORD]);
        g.play(id::OVERLORD);
        g.step(card(BARGE));
        g.step(NEXT);
        assert_eq!(g.pending(), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::OVERLORD), 1);
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.buys()), (8, 2));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::OVERLORD), 0);
    }

    /// Royal Carriage replays it while it is in play, and stays for a put-off replay.
    #[test]
    fn under_royal_carriage() {
        let mut g = ready(&[BARGE]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(BARGE);
        g.step(NOW);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(NEXT);
        assert_eq!((seen(&g), g.pending()), ((3, 2), 1));
        g.next_turn();
        assert_eq!([BARGE, id::ROYAL_CARRIAGE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
    }

    /// The next turn is the owner's next, an Outpost turn too.
    #[test]
    fn at_the_start_of_an_outpost_turn() {
        let mut g = ready(&[BARGE, id::OUTPOST]);
        g.set_actions(2);
        g.play(BARGE);
        g.step(NEXT);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, seen(&g), g.pending()), (TurnKind::Outpost, (6, 2), 0));
    }

    /// Dominion-Alchemy-Rules p.5: the possessor chooses, and it pays the possessed player at the
    /// start of that player's own next turn.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[BARGE], &[id::COPPER; 14], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(BARGE);
        assert_eq!(g.actor(), Some(P0));
        g.step(NEXT);
        assert_eq!(g.pending(), 1);
        g.next_turn();
        assert_eq!((g.turn(), g.pending()), ((P1, TurnKind::Normal, 3), 0));
    }

    /// Dominion2nd p.8: with one card left it draws through a shuffle, and with none it stays
    /// all the same. The cards are their owner's alone.
    #[test]
    fn with_a_reshuffle_and_nothing_to_draw() {
        let mut g = ready(&[BARGE]);
        g.arrange(P0, &[BARGE], &[id::GOLD], &[], &[id::ESTATE]);
        g.play(BARGE);
        g.step(NOW);
        assert_eq!(seen(&g), (2, 2));

        let mut g = ready(&[BARGE]);
        g.arrange(P0, &[BARGE], &[], &[], &[]);
        g.play(BARGE);
        g.step(NEXT);
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), BARGE), g.pending()), (1, 1));

        for choice in [NOW, NEXT] {
            alike(P1, drawing(&PILES, BARGE, 3), 2, move |g| {
                let legal = g.legal();
                if legal.contains(&choice) && g.asks().map(|a| a.1) == Some(Asker::Card(BARGE)) {
                    choice
                } else if legal.contains(&card(BARGE)) {
                    card(BARGE)
                } else if legal.contains(&Choice::Stop) {
                    Choice::Stop
                } else {
                    legal[0]
                }
            });
        }
    }
}
