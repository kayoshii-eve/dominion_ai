//! Two cards; the opponent gains a Curse.

use crate::card::prelude::*;

pub(crate) struct Witch;

impl Behavior for Witch {
    const ID: CardId = id::WITCH;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Witch>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Witch> for Hit {
    fn hit(self, h: Hook<'_, Witch>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

frames!(Witch => enum Frame {
    then Each(EachOther<Hit>),
});
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn witch_played(curses: u8) -> Game {
        let mut g = Game::new(&["Witch"]);
        g.drain(id::CURSE, 10 - curses);
        g.arrange(P0, &[id::WITCH], &[id::GOLD, id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::WITCH);
        g
    }

    /// Dominion2nd p.14: two cards, then the opponent receives a Curse, taken from the Supply into the
    /// discard pile, seen by both; nobody decides anything.
    #[test]
    fn witch_draws_two_and_curses_the_opponent() {
        let g = witch_played(10);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::SILVER)), (1, 1));
        assert_eq!((g.count(Loc::Discard(P1), id::CURSE), g.count(Loc::Supply, id::CURSE)), (1, 9));
        assert_eq!((g.top_of_discard(P1), g.seen(P0, Loc::Discard(P1), id::CURSE)), (Some(id::CURSE), 1));
        assert!(g.past_actions(), "no decision on the way");
    }

    /// Dominion2nd p.14: with the Curses gone, Witch still draws two.
    #[test]
    fn witch_with_no_curse_left_still_draws_two() {
        let g = witch_played(0);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P1), id::CURSE)), (2, 0));
    }

    /// Dominion2nd p.8, p.14: the cards Witch draws are seen by P0 alone. The worlds swap each
    /// card drawn, at every position, with a card in P0's hand; P1 cannot tell them apart
    /// through P1's next decision.
    #[test]
    fn the_cards_witch_draws_are_hidden_from_the_other_player() {
        alike(P1, drawing(&["Witch"], id::WITCH, 2), 1, playing(&[id::WITCH]));
    }
}
