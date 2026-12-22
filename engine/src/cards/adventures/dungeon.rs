//! One Action; two cards drawn, then two discarded. The same draw and discard again at the start
//! of the owner's next turn, until whose Clean-up it stays in play (Dominion-Adventures-Rules
//! p.11).

use crate::card::prelude::*;

pub(crate) struct Dungeon;

impl Behavior for Dungeon {
    const ID: CardId = id::DUNGEON;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Dungeon>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.add_actions(1);
    p.draw(owner, 2);
    p.pick(Discard { owner });
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Dungeon's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Dungeon> for NextTurn {
    fn resume(self, h: Hook<'_, Dungeon>, f: Fired) {
        let mut p = h.plan();
        p.draw(f.player, 2);
        p.pick(Discard { owner: f.player });
    }
}

/// Two cards, or the whole hand when it holds fewer, discarded at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Dungeon> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Dungeon>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Dungeon => enum Frame {
    later NextTurn(NextTurn),
    pick Discard(Discard),
});
holds!(NextTurn {});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Dungeon", "Throne Room", "Outpost", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn discard(g: &mut Game) {
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::DUNGEON)) {
            let c = g.legal()[0];
            g.step(c);
        }
    }

    fn state(g: &Game) -> (u16, u8, usize) {
        (g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::DUNGEON), g.pending())
    }

    /// Dominion-Adventures-Rules p.11: draw two and discard two, now and at the start of the
    /// next turn; it stays in play until that turn's Clean-up.
    #[test]
    fn draws_two_and_discards_two_now_and_next_turn() {
        let mut g = ready(&[id::DUNGEON, id::COPPER], &[id::COPPER; 20]);
        g.play(id::DUNGEON);
        assert_eq!(g.actions(), 1);
        discard(&mut g);
        assert_eq!((state(&g), g.size(Loc::Discard(P0))), ((1, 1, 1), 2));
        g.next_turn();
        g.next_turn();
        discard(&mut g);
        assert_eq!((g.turn().0, state(&g)), (P0, (5, 1, 0)));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::DUNGEON), 0);
    }

    /// Under Throne Room twice each time, and both cards stay.
    #[test]
    fn under_throne_room() {
        let mut g = ready(&[id::THRONE_ROOM, id::DUNGEON], &[id::COPPER; 20]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::DUNGEON));
        discard(&mut g);
        assert_eq!((state(&g), g.actions()), ((0, 1, 1), 2));
        g.next_turn();
        g.next_turn();
        for _ in 0..2 {
            if g.asks().map(|a| a.1) == Some(Asker::Turn(Phase::Start)) {
                g.step(card(id::DUNGEON));
            }
            discard(&mut g);
        }
        assert_eq!((g.count(Loc::InPlay(P0), id::THRONE_ROOM), g.pending()), (1, 0));
    }

    /// With one card to draw it draws that one and discards what it can; a shuffle gives the
    /// rest; with nothing anywhere it does nothing.
    #[test]
    fn with_a_short_deck_and_a_shuffle() {
        let mut g = ready(&[id::DUNGEON], &[id::GOLD]);
        g.play(id::DUNGEON);
        discard(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (0, 1));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::DUNGEON], &[id::GOLD], &[], &[id::SILVER, id::SILVER]);
        g.action_phase();
        g.play(id::DUNGEON);
        discard(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (0, 2, 1));

        let mut g = ready(&[id::DUNGEON], &[]);
        g.play(id::DUNGEON);
        assert_eq!((g.size(Loc::Hand(P0)), g.pending()), (0, 1));
    }

    /// At the start of an Outpost turn; in a possessed turn the possessed player draws and
    /// discards at the start of that player's next turn.
    #[test]
    fn in_an_outpost_turn_and_under_possession() {
        let mut g = ready(&[id::DUNGEON, id::OUTPOST], &[id::COPPER; 20]);
        g.play(id::DUNGEON);
        discard(&mut g);
        g.play(id::OUTPOST);
        g.next_turn();
        discard(&mut g);
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0)), g.pending()), (TurnKind::Outpost, 3, 0));

        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 20]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::DUNGEON], &[id::COPPER; 20], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::DUNGEON);
        discard(&mut g);
        assert_eq!((g.turn().1, g.pending()), (TurnKind::Possessed, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.actor()), (P1, Some(P1)));
        discard(&mut g);
        assert_eq!((g.size(Loc::Hand(P1)), g.pending()), (5, 0));
    }

    /// The cards drawn and the cards discarded under the top one are the owner's to know.
    #[test]
    fn the_other_player_does_not_learn_the_draw() {
        alike(P1, drawing(&PILES, id::DUNGEON, 2), 1, playing(&[id::DUNGEON, id::COPPER]));
    }

    /// A called Royal Carriage draws and discards again now and next turn
    /// (Dominion-Adventures-Rules p.14).
    #[test]
    fn under_royal_carriage() {
        let mut g = Game::with_carriage("Dungeon", &[id::DUNGEON], &[id::COPPER; 20]);
        g.play(id::DUNGEON);
        discard(&mut g);
        g.call_carriage();
        discard(&mut g);
        assert_eq!((g.size(Loc::Discard(P0)), g.actions()), (4, 2));
        assert_eq!(g.count(Loc::InPlay(P0), id::DUNGEON), 1);
    }

    /// Two cards discarded together, the swapped one under the Copper.
    #[test]
    fn the_other_player_does_not_learn_the_discards() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::DUNGEON, x, id::COPPER], &[id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
            g.play(id::DUNGEON);
        });
        let picks = [id::GOLD, id::SILVER].map(|x| [card(x), card(id::COPPER)]);
        alike_discarding(w, P0, [&picks[0], &picks[1]]);
    }
}
