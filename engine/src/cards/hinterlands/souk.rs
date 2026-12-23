//! A Buy and seven coins, less one for each card in hand, never below 0. Gained, up to two cards
//! from hand are trashed (Hinterlands-2022 p.6, `docs/rules/cards/hinterlands.md`).

use crate::card::prelude::*;

pub(crate) struct Souk;

impl Behavior for Souk {
    const ID: CardId = id::SOUK;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Souk>, me: Me) {
    let held = u8::try_from(h.hand_size(me.owner())).unwrap_or(u8::MAX);
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(7);
    p.lose_coins(held);
}

fn gained(h: Hook<'_, Souk>, f: Fired) {
    h.plan().pick(Trash { owner: f.player });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    owner: Player,
}

impl Selects<Souk> for Trash {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: 2 }
    }

    fn take(self, h: Hook<'_, Souk>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(Souk => enum Frame {
    pick Trash(Trash),
});
holds!(Trash { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 4] = ["Souk", "Throne Room", "Nomads", "Possession"];

    fn playing_with(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g
    }

    /// The hand counted is the one when it resolves, and coins already there fall too.
    #[test]
    fn its_coins_fall_with_the_hand_and_never_below_zero() {
        for (others, had, coins) in [(0, 0, 7), (3, 0, 4), (7, 0, 0), (8, 0, 0), (9, 1, 0), (8, 3, 2)] {
            let mut g = playing_with(&[&[id::SOUK][..], &[id::COPPER; 9][..others]].concat());
            g.add_coins(had);
            g.play(id::SOUK);
            assert_eq!((g.coins(), g.buys()), (coins, 2), "{others} cards, {had} coins");
        }
    }

    #[test]
    fn each_play_of_a_throne_room_counts_the_hand_again() {
        for &host in Host::of(id::SOUK) {
            let mut g = hosted(host, id::SOUK, &[id::ESTATE, id::ESTATE], &[]);
            host.again(&mut g);
            let n = host.plays();
            assert_eq!((g.coins(), g.buys() as u16), (5 * n, 1 + n), "{host:?}");
        }
    }

    #[test]
    fn gained_it_may_trash_up_to_two() {
        for (picks, trashed) in [(&[][..], 0), (&[id::ESTATE], 1), (&[id::ESTATE, id::NOMADS], 2)] {
            let mut g = playing_with(&[]);
            g.buy_phase(P0, &[id::COPPER, id::ESTATE, id::ESTATE, id::NOMADS]);
            g.add_coins(4);
            let before = g.size(Loc::Trash);
            g.step(card(id::SOUK));
            for &c in picks {
                g.step(card(c));
            }
            g.close(id::SOUK);
            assert_eq!(g.size(Loc::Trash) - before, trashed, "{picks:?}");
        }
    }

    #[test]
    fn in_a_possessed_turn_it_counts_the_possessed_hand() {
        let mut g = possessed(&["Souk"], &[id::SOUK, id::ESTATE], &[id::COPPER; 8]);
        g.play(id::SOUK);
        assert_eq!(g.coins(), 6);
    }

    /// With an empty hand the gain asks nothing.
    #[test]
    fn gained_with_an_empty_hand_it_trashes_nothing() {
        let mut g = playing_with(&[]);
        g.buy_phase(P0, &[id::COPPER]);
        g.add_coins(4);
        g.set_buys(2);
        let trash = g.size(Loc::Trash);
        g.step(card(id::SOUK));
        assert_eq!((g.size(Loc::Trash), g.asks().map(|a| a.1)), (trash, Some(Asker::Turn(Phase::Buy))));
    }

    /// With Cheap a trashed Catacombs gains a Souk, which trashes the next Catacombs, one window
    /// inside another.
    #[test]
    fn a_cheap_souk_and_catacombs_stay_within_the_stack_bound() {
        let k = Kingdom::from_names(&["Souk", "Catacombs"], &[]).expect("cards the loop runs");
        let bound = k.with_trait("Cheap", "Souk").expect("a pile that takes the Trait").stack_bound();
        let mut g = Game::traits(&["Souk", "Catacombs"], &[], &[("Cheap", "Souk")]);
        g.arrange(P0, &[id::CATACOMBS; 10], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.add_coins(6);
        g.step(card(id::SOUK));
        while g.asks().is_some_and(|a| a.1 != Asker::Turn(Phase::Buy)) {
            let legal = g.legal();
            let next = [id::SOUK, id::CATACOMBS].map(card).into_iter().find(|c| legal.contains(c));
            g.step(next.unwrap_or(legal[legal.len() - 1]));
        }
        assert!(g.max.stack > 16 && g.max.stack <= bound, "{} frames, bound {bound}", g.max.stack);
    }

    /// The same with Sewers, which trashes one more over each of those windows. Which source of a
    /// window goes first and what each pick takes change the depth, so the choices are drawn.
    #[test]
    fn a_cheap_souk_with_sewers_stays_within_the_stack_bound() {
        let k = Kingdom::from_names(&["Souk", "Catacombs"], &["Sewers"]).expect("cards the loop runs");
        let bound = k.with_trait("Cheap", "Souk").expect("a pile that takes the Trait").stack_bound();
        let hand = [[id::CATACOMBS; 8], [id::COPPER; 8]].concat();
        let (mut deepest, mut seed) = (0, 0x2545f4914f6cdd1du64);
        for _ in 0..300 {
            let mut g = Game::traits(&["Souk", "Catacombs"], &["Sewers"], &[("Cheap", "Souk")]);
            g.own(P0, id::SEWERS);
            g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Buy);
            g.add_coins(6);
            g.step(card(id::SOUK));
            // A window of the Buy phase asks under the phase's name too, one step on.
            while g.asks().is_some_and(|a| (a.1, a.2) != (Asker::Turn(Phase::Buy), 0)) {
                let legal = g.legal();
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let next = [id::SEWERS, id::SOUK, id::CATACOMBS].map(card).into_iter().find(|c| legal.contains(c));
                let drawn = legal[(seed >> 8) as usize % legal.len()];
                g.step(next.filter(|_| seed % 4 != 0).unwrap_or(drawn));
            }
            deepest = deepest.max(g.max.stack);
        }
        println!("Sewers and Cheap Souks: {deepest} frames, bound {bound}");
        assert!(deepest > 16 && deepest <= bound, "{deepest} frames, bound {bound}");
    }

    /// Debt is paid with the seven coins before the hand takes its part (Q-0021).
    #[test]
    fn debt_is_paid_between_the_coins_given_and_the_coins_lost() {
        for (paid, left) in [(3, 0), (1, 1)] {
            let mut g = Game::new(&["Souk"]);
            g.arrange(P0, &[&[id::SOUK][..], &[id::ESTATE; 5]].concat(), &[], &[], &[]);
            g.action_phase();
            g.set_debt(P0, 3);
            g.play(id::SOUK);
            assert_eq!((g.coins(), g.asks()), (7, Some((P0, Asker::Card(id::SOUK), 1))));
            for _ in 0..paid {
                g.step(Choice::PAY_DEBT);
            }
            // With the Debt paid off nothing is left to ask.
            if paid < 3 {
                g.step(Choice::Stop);
            }
            assert_eq!((g.coins(), g.debt(P0)), (left, 3 - paid));
        }
    }

    /// The possessor gains it, so the cards trashed are of the possessor's hand.
    #[test]
    fn a_possessor_trashes_from_their_own_hand() {
        let mut g = possessed(&["Souk"], &[], &[id::COPPER; 8]);
        g.buy_phase(P1, &[id::COPPER]);
        g.add_coins(4);
        g.step(card(id::SOUK));
        assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((P0, Asker::Card(id::SOUK))));
    }
}
