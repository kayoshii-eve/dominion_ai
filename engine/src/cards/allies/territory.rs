//! A point for each name among its owner's Victory cards; gained, a Gold for each empty pile of the
//! Supply (`docs/rules/cards/allies.md`, Territory).

use crate::card::prelude::*;

pub(crate) struct Territory;

impl Behavior for Territory {
    const ID: CardId = id::TERRITORY;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(s: &State, p: Player) -> i16 {
    let mut names = 0;
    s.each_owned(p, &mut |_, types, _| names += i16::from(types.has(Types::VICTORY)));
    names
}

/// The piles are counted once, after it left its own (Allies-2023 p.8): a pile that the Golds empty
/// adds none.
fn gained(h: Hook<'_, Territory>, f: Fired) {
    let left = h.state().empty_supply_piles();
    if left > 0 {
        h.plan().then(Golds { player: f.player, left });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Golds {
    player: Player,
    left: u8,
}

impl Then<Territory> for Golds {
    fn resume(self, h: Hook<'_, Territory>) {
        let gold = h.state().slot_of(id::GOLD);
        let mut p = h.plan();
        if let Some(gold) = gold {
            p.gain(self.player, gold, GainTo::Discard);
        }
        if self.left > 1 {
            p.then(Golds { left: self.left - 1, ..self });
        }
    }
}

frames!(Territory => enum Frame {
    then Golds(Golds),
});
holds!(Golds { player, left });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step};

    const T: CardId = id::TERRITORY;

    /// `g` with `left` Territories alone in their pile.
    fn bare(g: &mut Game, left: u8) {
        for (c, n) in [(id::BATTLE_PLAN, 4), (id::ARCHER, 4), (id::WARLORD, 4), (T, 4 - left)] {
            g.drain(c, n);
        }
    }

    fn gain(g: &mut Game) {
        let step = Step::Gain { player: P0, card: g.slot(T), to: GainTo::Discard, own: true, bought: false };
        g.run_steps(&[step]);
    }

    /// Allies-2023 p.8: each name of a Victory card once, its own too, for each Territory.
    #[test]
    fn a_point_for_each_name_of_a_victory_card() {
        let mut g = Game::new(&["Battle Plan", "Village"]);
        g.arrange(P0, &[T, T], &[id::ESTATE, id::ESTATE, id::DUCHY], &[id::COPPER, id::CURSE], &[id::VILLAGE]);
        g.arrange(P1, &[T], &[], &[], &[]);
        assert_eq!(g.vp(), [3 + 3 + 1 + 1 + 3 - 1, 1]);
    }

    /// Golds one after the other for the empty piles, its own pile counted when it was the last.
    #[test]
    fn a_gold_for_each_empty_pile_its_own_counted_after_it_left() {
        for (left, empty, golds) in [(2, 0, 0), (1, 0, 1), (2, 1, 1), (1, 1, 2)] {
            let mut g = Game::new(&["Battle Plan", "Village"]);
            bare(&mut g, left);
            g.arrange(P0, &[], &[], &[], &[]);
            if empty == 1 {
                g.drain(id::VILLAGE, 10);
            }
            gain(&mut g);
            assert_eq!(g.count(Loc::Discard(P0), id::GOLD), golds, "{left} left, {empty} empty");
        }
    }

    /// The count is taken once: the last Gold empties its pile and adds none; and no more come than
    /// there are.
    #[test]
    fn the_gold_pile_emptied_by_it_does_not_count() {
        let mut g = Game::new(&["Battle Plan", "Village"]);
        bare(&mut g, 1);
        g.arrange(P0, &[], &[], &[], &[]);
        g.drain(id::VILLAGE, 10);
        g.drain(id::GOLD, 29);
        gain(&mut g);
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
    }

    /// A Watchtower in hand answers the Territory and then each Gold.
    #[test]
    fn a_watchtower_answers_each_gain() {
        let mut g = Game::new(&["Battle Plan", "Village", "Watchtower"]);
        bare(&mut g, 1);
        g.drain(id::VILLAGE, 10);
        g.arrange(P0, &[id::WATCHTOWER], &[], &[], &[]);
        gain(&mut g);
        let mut asked = 0;
        while let Some(Choice::Card(c)) = g.legal().iter().copied().find(|c| *c == card(id::WATCHTOWER)) {
            g.step(card(c));
            asked += 1;
            g.step(Choice::Mode(0));
            while g.asks().is_some_and(|a| a.1 == Asker::Card(id::WATCHTOWER)) {
                g.step(g.legal()[0]);
            }
            assert!(asked < 9);
        }
        assert_eq!(asked, 3);
    }
}
