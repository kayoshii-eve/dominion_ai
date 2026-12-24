//! An Action and a coin; until its player's next turn no other player's Attack affects them; at the
//! start of that turn, a coin (`docs/rules/cards/seaside.md`, Lighthouse).

use crate::card::prelude::*;

pub(crate) struct Lighthouse;

impl Behavior for Lighthouse {
    const ID: CardId = id::LIGHTHOUSE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Lighthouse>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_coins(1);
    p.unaffected_until_next_turn(me);
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Lighthouse> for NextTurn {
    fn resume(self, h: Hook<'_, Lighthouse>, _f: Fired) {
        h.plan().add_coins(1);
    }
}

frames!(Lighthouse => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Lighthouse", "Witch", "Moat", "Possession", "Throne Room", "Village"];

    /// P0 has played a Lighthouse and P1 is at its Action decision with `theirs`.
    fn lit(theirs: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::LIGHTHOUSE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::LIGHTHOUSE);
        assert_eq!((g.actions(), g.coins()), (1, 1));
        g.next_turn();
        g.arrange(P1, theirs, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    fn curses(g: &Game, p: Player) -> u8 {
        g.count(Loc::Discard(p), id::CURSE)
    }

    /// Seaside2nd p.4: no Attack of the other player's turn reaches its owner, the coin comes, and
    /// after the start of that turn the next Attack does.
    #[test]
    fn no_attack_of_another_player_reaches_its_owner_until_their_next_turn() {
        let mut g = lit(&[id::WITCH, id::WITCH]);
        g.set_actions(2);
        g.play(id::WITCH);
        g.play(id::WITCH);
        assert_eq!((curses(&g, P0), g.count(Loc::InPlay(P0), id::LIGHTHOUSE)), (0, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.pending()), (P0, 1, 0));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::LIGHTHOUSE), 0);
        g.arrange(P1, &[id::WITCH], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::WITCH);
        assert_eq!(curses(&g, P0), 1);
    }

    /// Its owner's own Attack reaches the other player.
    #[test]
    fn its_owner_s_attacks_are_not_kept_off() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::LIGHTHOUSE, id::WITCH], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::LIGHTHOUSE);
        g.play(id::WITCH);
        assert_eq!([P0, P1].map(|p| curses(&g, p)), [0, 1]);
    }

    /// The window of the Attack opens all the same: a Moat may be shown in it, and changes nothing.
    #[test]
    fn a_reaction_may_still_answer_the_attack() {
        for shown in [true, false] {
            let mut g = lit(&[id::WITCH]);
            g.arrange(P0, &[id::MOAT], &[id::COPPER; 5], &[], &[]);
            g.play(id::WITCH);
            assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 1)));
            g.step(if shown { card(id::MOAT) } else { Choice::Stop });
            g.close(id::MOAT);
            assert_eq!(curses(&g, P0), 0, "shown: {shown}");
        }
    }

    /// A possessed player's Attack is that player's: it does not reach the possessor's Lighthouse. A
    /// Lighthouse the possessed player plays guards the possessed player, on into the turn after.
    #[test]
    fn in_a_possessed_turn_the_players_are_those_of_the_cards() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::LIGHTHOUSE, id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::WITCH, id::LIGHTHOUSE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::LIGHTHOUSE);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
        g.play(id::LIGHTHOUSE);
        g.play(id::WITCH);
        assert_eq!([P0, P1].map(|p| curses(&g, p)), [0, 0]);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.coins()), (P1, TurnKind::Normal, 1), "its owner's next turn");
        g.next_turn();
        g.arrange(P0, &[id::WITCH], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::WITCH);
        assert_eq!([P0, P1].map(|p| curses(&g, p)), [0, 1]);
    }

    /// Two plays guard once and give two coins.
    #[test]
    fn played_twice_it_gives_its_coins_twice() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::LIGHTHOUSE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::LIGHTHOUSE));
        assert_eq!((g.actions(), g.coins()), (2, 2));
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.pending()), (P0, 2, 0));
    }
}
