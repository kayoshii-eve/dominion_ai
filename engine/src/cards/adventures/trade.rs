//! An Event: trash up to two cards from hand, then gain a Silver for each one trashed
//! (Dominion-Adventures-Rules p.19).

use crate::card::prelude::*;

pub(crate) struct Trade;

impl Behavior for Trade {
    const ID: CardId = id::TRADE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Trade>, buyer: Player) {
    h.plan().pick(TrashUpToTwo { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashUpToTwo {
    buyer: Player,
}

impl Selects<Trade> for TrashUpToTwo {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, s: &State) -> SetSpec {
        let max = s.size(Loc::Hand(self.buyer)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.buyer), min: 0, max }
    }

    fn take(self, h: Hook<'_, Trade>, sel: Selection) -> Spent {
        let silver = h.state().slot_of(id::SILVER);
        let trashed = sel.len();
        let mut p = h.plan();
        let spent = p.trash_selected(sel);
        if let Some(silver) = silver {
            for _ in 0..trashed {
                p.gain(self.buyer, silver, GainTo::Discard);
            }
        }
        spent
    }
}

frames!(Trade => enum Frame {
    pick TrashUpToTwo(TrashUpToTwo),
});
holds!(TrashUpToTwo { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::TRADE);

    /// P0 at its Buy decision with a Festival and `golds` Golds played (2 Buys; 2 coins and 3 a
    /// Gold) and `rest` left in hand.
    fn buying(golds: usize, rest: &[CardId]) -> Game {
        let kingdom = Kingdom::from_names(&["Festival"], &["Trade"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        let hand = [&[id::FESTIVAL][..], &vec![id::GOLD; golds], rest].concat();
        g.arrange(P0, &hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        for _ in 0..golds {
            g.step(card(id::GOLD));
        }
        if g.asks().is_some_and(|a| a.1 == Asker::Turn(Phase::Treasure)) {
            g.step(Choice::Stop);
        }
        g
    }

    fn pick(g: &mut Game, cards: &[CardId]) {
        for &c in cards {
            g.step(card(c));
        }
        if g.asks().is_some_and(|a| a.1 == Asker::Card(id::TRADE)) {
            g.step(Choice::Stop);
        }
    }

    /// Estates trashed since `before`, Silvers gained, cards in hand.
    fn after(g: &Game, before: u8) -> (u8, u8, u16) {
        let trashed = g.count(Loc::Trash, id::ESTATE) - before;
        (trashed, g.count(Loc::Discard(P0), id::SILVER), g.size(Loc::Hand(P0)))
    }

    /// Dominion-Adventures-Rules p.19: two trashed cards, two Silvers; one, one; none, none.
    #[test]
    fn a_silver_for_each_card_trashed() {
        for n in 0..=2usize {
            let mut g = buying(1, &[id::ESTATE, id::ESTATE, id::ESTATE]);
            let before = g.count(Loc::Trash, id::ESTATE);
            g.step(EVENT);
            pick(&mut g, &vec![id::ESTATE; n]);
            assert_eq!(after(&g, before), (n as u8, n as u8, 3 - n as u16), "{n}");
        }
    }

    /// An empty hand trashes nothing; an empty Silver pile gives nothing for the trash.
    #[test]
    fn with_an_empty_hand_or_no_silver() {
        let mut g = buying(1, &[]);
        g.step(EVENT);
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.size(Loc::Hand(P0))), (0, 0));

        let mut g = buying(1, &[id::ESTATE, id::ESTATE]);
        g.drain(id::SILVER, 40);
        let before = g.count(Loc::Trash, id::ESTATE);
        g.step(EVENT);
        pick(&mut g, &[id::ESTATE, id::ESTATE]);
        assert_eq!(after(&g, before), (2, 0, 0));
    }

    /// Twice with exactly ten coins and two Buys; after an Event no Treasure is offered.
    #[test]
    fn bought_twice_and_no_treasure_after_it() {
        let mut g = buying(3, &[id::ESTATE, id::ESTATE, id::ESTATE, id::GOLD]);
        assert_eq!((g.coins(), g.buys()), (11, 2));
        let before = g.count(Loc::Trash, id::ESTATE);
        g.step(EVENT);
        pick(&mut g, &[id::ESTATE]);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Buy)), "no Treasure after an Event");
        g.step(EVENT);
        pick(&mut g, &[id::ESTATE]);
        assert_eq!(g.count(Loc::Trash, id::ESTATE) - before, 2);
        assert_eq!(g.s.owned(P0), 18, "18 arranged, two trashed, two Silvers");
    }

    /// In a possessed turn the trashed cards come back to their owner at its end, and the
    /// possessor gains the Silver (Dominion-Alchemy-Rules p.5).
    #[test]
    fn in_a_possessed_turn() {
        let kingdom = Kingdom::from_names(&["Possession"], &["Trade"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GOLD, id::GOLD, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.next_turn();
        g.step(card(id::GOLD));
        g.step(card(id::GOLD));
        let before = g.count(Loc::Trash, id::ESTATE);
        g.step(EVENT);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (1, 0));
        if g.turn().1 == TurnKind::Possessed {
            g.next_turn();
        }
        assert_eq!(g.count(Loc::Trash, id::ESTATE), before, "it went back to its owner");
    }

    /// The cards kept are the owner's to know.
    #[test]
    fn the_other_player_does_not_learn_the_hand() {
        let w = worlds(&["Village"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::COPPER, id::ESTATE, x], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::ESTATE]));
    }
}
