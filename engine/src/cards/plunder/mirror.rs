//! An Event: one more Buy, and the next time its buyer gains an Action card this turn, they gain a
//! copy of it from the Supply (DomPlunder p.11). Bought three times, that one gain brings three.

use crate::card::prelude::*;

pub(crate) struct Mirror;

impl Behavior for Mirror {
    const ID: CardId = id::MIRROR;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Mirror>, buyer: Player) {
    let mut p = h.plan();
    p.add_buys(1);
    p.next_time_this_turn(buyer, When::Gain, ActionGained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ActionGained;

impl Later<Mirror> for ActionGained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|card| s.types_of(card).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Mirror>, f: Fired) {
        if let Some(card) = f.moved.filter(|&card| h.state().in_supply(card)) {
            h.plan().gain(f.player, card, GainTo::Discard);
        }
    }
}

frames!(Mirror => enum Frame {
    each ActionGained(ActionGained),
});
holds!(ActionGained {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const MIRROR: Choice = Choice::Card(id::MIRROR);

    fn bought(times: usize, golds: usize) -> Game {
        let mut g = Game::traits(&["Border Village", "Village", "Workshop", "Possession"], &["Mirror"], &[]);
        g.buy_phase(P0, &vec![id::GOLD; golds]);
        for _ in 0..times {
            g.step(MIRROR);
        }
        g
    }

    /// DomPlunder p.11: the next Action gained, not a Treasure before it, and not a second one.
    #[test]
    fn it_copies_the_next_action_gained_and_no_other_card() {
        let mut g = bought(1, 5);
        assert_eq!((g.coins(), g.buys()), (12, 1));
        g.set_buys(3);
        for (c, had) in [(id::SILVER, 1), (id::VILLAGE, 2), (id::WORKSHOP, 1)] {
            g.step(card(c));
            assert_eq!(g.count(Loc::Discard(P0), c), had, "{}", c.name());
        }
    }

    /// DomPlunder p.11: bought three times, one gain brings three more, whose own gains bring none.
    #[test]
    fn three_bring_three_copies_of_one_card() {
        let mut g = bought(3, 5);
        g.set_buys(2);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 4);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 5, "all three are used up");
    }

    /// It belongs to the gain that came first: the Action a Border Village brings inside that gain's
    /// window finds it taken, whichever its owner resolves first (`docs/rules/cards/plunder.md`).
    #[test]
    fn a_gain_inside_the_first_one_does_not_take_it() {
        for (times, brought_first) in [(1, true), (1, false), (3, true)] {
            let mut g = bought(times, 6);
            g.set_buys(2);
            g.step(card(id::BORDER_VILLAGE));
            assert!(g.legal().contains(&MIRROR) && g.legal().contains(&card(id::BORDER_VILLAGE)), "{:?}", g.legal());
            g.step(if brought_first { card(id::BORDER_VILLAGE) } else { MIRROR });
            // Each Border Village brings a Workshop; what is left is Mirror's or another's own.
            while g.asks() != Some((P0, Asker::Turn(Phase::Buy), 0)) {
                let wanted = [card(id::WORKSHOP), card(id::BORDER_VILLAGE), MIRROR];
                g.step(wanted.into_iter().find(|c| g.legal().contains(c)).expect("one of them"));
            }
            let has = |c| g.count(Loc::Discard(P0), c);
            let n = times as u8 + 1;
            assert_eq!((has(id::BORDER_VILLAGE), has(id::WORKSHOP)), (n, n), "{times} {brought_first}");
        }
    }

    /// DomPlunder p.11: no copy left in the Supply brings nothing, and the purchase is used up.
    #[test]
    fn with_no_copy_left_it_brings_nothing() {
        let mut g = bought(1, 5);
        g.set_buys(2);
        g.drain(id::VILLAGE, 9);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
        g.step(card(id::WORKSHOP));
        assert_eq!(g.count(Loc::Discard(P0), id::WORKSHOP), 1);
    }

    /// It ends with the turn.
    #[test]
    fn it_ends_with_the_turn() {
        let mut g = bought(1, 5);
        g.step(Choice::Stop);
        g.buy_phase(P0, &[id::GOLD]);
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
    }

    /// `docs/rules/cards/alchemy.md`, Possession: the possessor gains the card, so the possessed
    /// player who bought the Event gains nothing and it does nothing.
    #[test]
    fn bought_in_a_possessed_turn_it_brings_nothing() {
        let mut g = Game::traits(&["Village", "Possession"], &["Mirror"], &[]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GOLD; 3], &[], &[], &[]);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        assert_eq!((g.turn().1, g.coins()), (TurnKind::Possessed, 9));
        g.step(MIRROR);
        g.step(card(id::VILLAGE));
        assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::VILLAGE)), [1, 0]);
    }
}
