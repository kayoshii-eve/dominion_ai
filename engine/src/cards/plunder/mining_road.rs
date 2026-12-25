//! An Action, a Buy and two coins; once this turn, when its player gains a Treasure, they may play it
//! (DomPlunder p.6). A gain they leave alone does not use it (Q-0760).

use crate::card::prelude::*;

pub(crate) struct MiningRoad;

impl Behavior for MiningRoad {
    const ID: CardId = id::MINING_ROAD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, MiningRoad>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_buys(1);
    p.add_coins(2);
    p.once_this_turn(me.owner(), When::Gain, TreasureGained);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TreasureGained;

impl Later<MiningRoad> for TreasureGained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.lies && f.moved.is_some_and(|card| s.types_of(card).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, MiningRoad>, _f: Fired) {
        h.plan().play_moved();
    }
}

frames!(MiningRoad => enum Frame {
    each TreasureGained(TreasureGained),
});
holds!(TreasureGained {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step, When};

    const ROAD: Choice = Choice::Card(id::MINING_ROAD);
    const PILES: [&str; 6] = ["Mining Road", "Workshop", "Watchtower", "Crown", "Anvil", "Village"];

    /// P0 has played `roads` Mining Roads and holds `hand` and a Village, in the Action phase, which so
    /// goes on being asked for.
    fn ready(roads: usize, hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[&vec![id::MINING_ROAD; roads], hand, &[id::VILLAGE]].concat(), &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        for _ in 0..roads {
            g.play(id::MINING_ROAD);
        }
        g
    }

    fn offers(g: &Game) -> bool {
        g.legal().contains(&ROAD) && g.asks().is_some_and(|a| a.2 == 1)
    }

    fn workshop(g: &mut Game, c: CardId) {
        g.step(card(id::WORKSHOP));
        g.step(card(c));
    }

    /// DomPlunder p.6: a Treasure gained in the Action phase is played there, once this turn; an
    /// Action is not.
    #[test]
    fn it_plays_a_treasure_gained_in_the_action_phase_once() {
        let mut g = ready(1, &[id::WORKSHOP; 3]);
        g.set_actions(5);
        assert_eq!((g.coins(), g.buys()), (2, 2));
        workshop(&mut g, id::VILLAGE);
        assert!(!offers(&g), "no Treasure");
        workshop(&mut g, id::SILVER);
        assert_eq!(g.legal(), vec![Choice::Stop, ROAD]);
        g.step(ROAD);
        assert_eq!((g.count(Loc::InPlay(P0), id::SILVER), g.coins()), (1, 4));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
        workshop(&mut g, id::SILVER);
        assert!(!offers(&g), "it is used up");
    }

    /// A gain left alone does not use it, and it is asked once for each (Q-0760).
    #[test]
    fn left_alone_it_waits_for_a_later_gain() {
        let mut g = ready(1, &[id::WORKSHOP; 2]);
        g.set_actions(5);
        workshop(&mut g, id::SILVER);
        g.step(Choice::Stop);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)), "asked once for this gain");
        workshop(&mut g, id::SILVER);
        g.step(ROAD);
        assert_eq!((g.count(Loc::InPlay(P0), id::SILVER), g.count(Loc::Discard(P0), id::SILVER)), (1, 1));
    }

    /// DomPlunder p.6: two plays are two uses, and one gain takes one of them at most.
    #[test]
    fn two_play_two_treasures_and_not_one_twice() {
        let mut g = ready(2, &[id::WORKSHOP; 3]);
        g.set_actions(5);
        for left in [true, true, false] {
            workshop(&mut g, id::SILVER);
            assert_eq!(offers(&g), left);
            if left {
                g.step(ROAD);
                assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)), "one use a gain");
            }
        }
        let mut g = ready(2, &[id::WORKSHOP]);
        g.set_actions(5);
        workshop(&mut g, id::SILVER);
        g.step(Choice::Stop);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)), "one no for both");
    }

    /// `docs/rules/turn-structure.md` W11: not a card another effect has moved.
    #[test]
    fn a_treasure_another_effect_moved_is_not_played() {
        let mut g = ready(1, &[id::WORKSHOP, id::WATCHTOWER]);
        g.set_actions(5);
        workshop(&mut g, id::SILVER);
        assert!(offers(&g));
        g.step(card(id::WATCHTOWER));
        g.step(g.legal()[0]);
        assert!(!offers(&g), "{:?}", g.asks());
    }

    /// In the Buy phase the Treasure's coins come to the purchases left, and no Treasure is asked
    /// for again.
    #[test]
    fn in_the_buy_phase_no_treasure_is_asked_for_again() {
        let mut g = ready(1, &[id::SILVER, id::SILVER, id::COPPER]);
        g.until(P0, Phase::Treasure);
        g.step(card(id::SILVER));
        g.until(P0, Phase::Buy);
        let coins = g.coins();
        g.step(card(id::SILVER));
        g.step(ROAD);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
        assert_eq!((g.coins(), g.buys()), (coins - 3 + 2, 1));
    }

    /// The gained Treasure's whole play stands over the gain's window: an Anvil it plays gains, and the
    /// second Mining Road plays that card there.
    #[test]
    fn a_treasure_it_plays_gains_one_that_the_second_plays() {
        let mut g = ready(2, &[id::WORKSHOP, id::COPPER]);
        g.set_actions(5);
        workshop(&mut g, id::ANVIL);
        g.step(ROAD);
        g.step(card(id::COPPER));
        g.step(card(id::SILVER));
        g.step(ROAD);
        assert_eq!([id::ANVIL, id::SILVER].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
        let (stack, _, pinned) = g.bounds(&PILES);
        assert!(g.max.stack <= stack && g.max.pinned <= pinned, "{:?} of {stack}, {pinned}", g.max);
    }

    /// One registered inside a gain's window does not hear that gain, also when the one that heard it
    /// was used in between.
    #[test]
    fn one_registered_in_the_window_does_not_hear_its_gain() {
        let mut g = ready(1, &[id::WORKSHOP]);
        g.set_actions(5);
        workshop(&mut g, id::SILVER);
        assert!(offers(&g));
        let gold = g.slot(id::GOLD);
        g.run_steps(&[Step::Gain { player: P0, card: gold, to: GainTo::Discard, own: true, bought: false }]);
        g.step(ROAD);
        assert_eq!(g.count(Loc::InPlay(P0), id::GOLD), 1);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)), "the Silver's window has none left");

        let mut g = ready(1, &[id::WORKSHOP; 2]);
        g.set_actions(5);
        workshop(&mut g, id::SILVER);
        g.run_plan::<super::MiningRoad>(|mut p| p.once_this_turn(P0, When::Gain, super::TreasureGained));
        g.step(ROAD);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
        workshop(&mut g, id::SILVER);
        assert!(offers(&g), "the second waits for a later gain");
    }
}
