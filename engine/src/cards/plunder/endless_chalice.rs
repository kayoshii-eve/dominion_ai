//! A coin and a Buy, now and at the start of each later turn of its player: it stays in play to the
//! end of the game (DomPlunder p.9).

use crate::card::prelude::*;

pub(crate) struct EndlessChalice;

impl Behavior for EndlessChalice {
    const ID: CardId = id::ENDLESS_CHALICE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, EndlessChalice>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.add_buys(1);
    p.each_turn(me, EachTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct EachTurn;

impl Later<EndlessChalice> for EachTurn {
    fn resume(self, h: Hook<'_, EndlessChalice>, _f: Fired) {
        let mut p = h.plan();
        p.add_coins(1);
        p.add_buys(1);
    }
}

frames!(EndlessChalice => enum Frame {
    each EachTurn(EachTurn),
});
holds!(EachTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const C: CardId = id::COPPER;

    /// DomPlunder p.9: a coin and a Buy at once and at each start of its player's turns, never
    /// discarded. Two of them, one played three times, each give theirs.
    #[test]
    fn it_gives_at_each_start_and_stays() {
        let mut g = Game::at_treasures(
            &["King's Cache"],
            &[id::KINGS_CACHE, id::ENDLESS_CHALICE, id::ENDLESS_CHALICE],
            &[C; 30],
        );
        g.play(id::KINGS_CACHE);
        g.step(card(id::ENDLESS_CHALICE));
        g.play(id::ENDLESS_CHALICE);
        assert_eq!((g.coins(), g.buys()), (4, 5));
        for _ in 0..3 {
            g.next_turn();
            assert_eq!((g.turn().0, g.coins(), g.buys()), (P1, 0, 1), "not in the other player's turn");
            g.next_turn();
            assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, 4, 5));
            assert_eq!(
                (g.count(Loc::InPlay(P0), id::ENDLESS_CHALICE), g.count(Loc::InPlay(P0), id::KINGS_CACHE)),
                (2, 1)
            );
        }
    }

    /// The marks of the start-of-turn window lie below what it fires.
    #[test]
    fn the_stack_stays_within_the_bound() {
        let mut g = Game::loots(&["Caravan"], &[]);
        g.arrange(P0, &[id::CARAVAN, id::ENDLESS_CHALICE], &[C], &[C; 4], &[C; 4]);
        g.action_phase();
        g.play(id::CARAVAN);
        g.until(P0, Phase::Treasure);
        g.play(id::ENDLESS_CHALICE);
        let bound = Kingdom::on_trial(&["Jewelled Egg", "Caravan"], &[]).expect("runs").stack_bound();
        g.next_turn();
        g.next_turn();
        assert_eq!(g.legal(), [card(id::CARAVAN), card(id::ENDLESS_CHALICE)], "its player orders the two");
        g.step(card(id::CARAVAN));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (1, 6));
        assert!(g.max.stack <= bound, "{} of {bound}", g.max.stack);
    }
}
