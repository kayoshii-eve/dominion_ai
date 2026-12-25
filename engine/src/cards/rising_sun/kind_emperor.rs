//! A Prophecy: who takes the last Sun gains an Action card to the hand, at once, and so does each
//! player at the start of their later turns (RisingSun-2024 p.9).

use crate::card::prelude::*;

pub(crate) struct KindEmperor;

impl Behavior for KindEmperor {
    const ID: CardId = id::KIND_EMPEROR;
    const LAST_SUN: Option<SunFn<Self>> = Some(gain);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Table, optional: false, fire }];
    const WANTS: Option<WantsFn> = Some(|s, _| s.any(Loc::Supply, &|k| gainable(s, k)));
}

/// Whatever it costs: a Debt cost is not taken.
fn gainable(s: &State, card: Slot) -> bool {
    s.in_supply(card) && s.types_of(card).has(Types::ACTION)
}

fn gain(h: Hook<'_, KindEmperor>, owner: Player) {
    h.plan().ask(GainAction { owner });
}

fn fire(h: Hook<'_, KindEmperor>, f: Fired) {
    gain(h, f.player);
}

/// Required while a pile offers an Action card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAction {
    owner: Player,
}

impl Decide<KindEmperor> for GainAction {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        gainable(s, card)
    }

    fn resume(self, h: Hook<'_, KindEmperor>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

frames!(KindEmperor => enum Frame {
    ask GainAction(GainAction),
});
holds!(GainAction { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::Step;

    const EMPEROR: Asker = Asker::Card(id::KIND_EMPEROR);

    fn game(piles: &[&str]) -> Game {
        let k = Kingdom::from_names(&[&["Poet"], piles].concat(), &["Kind Emperor"]).expect("cards the loop runs");
        Game::of(k, Rules::default(), 17)
    }

    fn ready(piles: &[&str], sun: u8, hand: &[CardId]) -> Game {
        let mut g = game(piles);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.set_sun(sun);
        g
    }

    /// The gain comes in the middle of the Omen, before its card and its Action. It is required, whatever
    /// the card costs, and no Debt comes with one that costs Debt.
    #[test]
    fn who_takes_the_last_sun_gains_an_action_to_the_hand_before_the_omen_goes_on() {
        let mut g = ready(&["Village", "Engineer", "Familiar", "Harem"], 1, &[id::POET]);
        g.play(id::POET);
        assert_eq!((g.asks(), g.size(Loc::Hand(P0)), g.actions()), (Some((P0, EMPEROR, 0)), 0, 0));
        g.accepted(&[id::POET, id::VILLAGE, id::ENGINEER, id::FAMILIAR].map(card));
        g.step(card(id::ENGINEER));
        assert_eq!((g.count(Loc::Hand(P0), id::ENGINEER), g.debt(P0), g.actions()), (1, 0, 1));
        assert_eq!(g.size(Loc::Hand(P0)), 3, "the card of the Omen and the one shown came after");
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::ENGINEER), 1);
    }

    /// Each player at the start of each of their turns, and nobody before the last Sun is taken.
    #[test]
    fn each_player_gains_one_at_the_start_of_each_turn_after() {
        let mut g = ready(&["Village"], 2, &[id::POET]);
        g.play(id::POET);
        g.next_turn();
        assert_eq!((g.turn().0, g.asks().map(|a| a.1)), (P1, Some(Asker::Turn(Phase::Treasure))), "no gain yet");
        g.next_turn();
        g.arrange(P0, &[id::POET], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POET);
        g.step(card(id::VILLAGE));
        for p in [P1, P0] {
            let had = g.count(Loc::Supply, id::VILLAGE);
            while g.asks() != Some((p, EMPEROR, 0)) {
                g.step(if g.legal().contains(&Choice::Stop) { Choice::Stop } else { g.legal()[0] });
            }
            g.step(card(id::VILLAGE));
            assert_eq!((g.turn().0, g.count(Loc::Supply, id::VILLAGE)), (p, had - 1));
            assert_eq!(g.count(Loc::Hand(p), id::VILLAGE), 1);
        }
    }

    /// Beside a Duration at the start of a turn the player picks the order, and cannot decline.
    #[test]
    fn at_the_start_of_a_turn_it_stands_beside_a_duration() {
        let mut g = ready(&["Village", "Caravan"], 1, &[id::POET, id::CARAVAN]);
        g.play(id::POET);
        g.step(card(id::VILLAGE));
        g.play(id::CARAVAN);
        while !(g.turn().0 == P0 && g.asks().is_some_and(|a| a.1 == Asker::Turn(Phase::Start))) {
            g.step(if g.legal().contains(&Choice::Stop) { Choice::Stop } else { g.legal()[0] });
        }
        g.accepted(&[id::CARAVAN, id::KIND_EMPEROR].map(card));
        g.step(card(id::KIND_EMPEROR));
        g.step(card(id::VILLAGE));
        assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((P0, Asker::Turn(Phase::Action))), "once in the window");
        assert_eq!(g.size(Loc::Hand(P0)), 7);
    }

    /// The last Sun taken inside the window of the turn's start: the gain at that moment is the only one
    /// of that turn (Q-0229), and the next turn has its own.
    #[test]
    fn a_last_sun_taken_at_the_start_of_a_turn_gives_one_gain_in_that_turn() {
        let mut g = game(&["Village", "Caravan"]);
        g.arrange(P0, &[id::CARAVAN], &[id::COPPER; 12], &[], &[]);
        g.ask_everything();
        g.action_phase();
        g.play(id::CARAVAN);
        g.set_sun(1);
        while !(g.turn().0 == P0 && g.asks().is_some_and(|a| a.1 == Asker::Turn(Phase::Start))) {
            g.step(if g.legal().contains(&Choice::Stop) { Choice::Stop } else { g.legal()[0] });
        }
        g.run_steps(&[Step::TakeSun { player: P0 }]);
        g.step(card(id::VILLAGE));
        g.accepted(&[card(id::CARAVAN)]);
        g.step(card(id::CARAVAN));
        assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((P0, Asker::Turn(Phase::Action))));
        while g.turn().0 == P0 {
            g.step(if g.legal().contains(&Choice::Stop) { Choice::Stop } else { g.legal()[0] });
        }
        assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Start), 1)));
        assert_eq!(g.legal(), [card(id::KIND_EMPEROR)], "alone in the window of the next turn");
    }

    /// With no Action card in the Supply nothing is asked.
    #[test]
    fn without_an_action_in_the_supply_nothing_happens() {
        let mut g = ready(&[], 1, &[id::POET]);
        g.drain(id::POET, g.count(Loc::Supply, id::POET));
        g.play(id::POET);
        assert_eq!((g.sun(), g.size(Loc::Hand(P0)), g.actions()), (0, 2, 1));
        g.next_turn();
        assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((P1, Asker::Turn(Phase::Treasure))));
    }

    /// In a possessed turn the possessor picks and gains the card, to their discard pile.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_the_card() {
        let k = Kingdom::from_names(&["Poet", "Possession", "Village"], &["Kind Emperor"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::POET], &[id::COPPER; 8], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.set_sun(1);
        g.play(id::POET);
        assert_eq!((g.actor(), g.asks()), (Some(P0), Some((P1, EMPEROR, 0))));
        let had = g.count(Loc::Hand(P1), id::VILLAGE);
        g.step(card(id::VILLAGE));
        let there = [Loc::Hand(P0), Loc::Discard(P0)].map(|at| g.count(at, id::VILLAGE));
        assert_eq!((g.count(Loc::Hand(P1), id::VILLAGE), there), (had, [0, 1]));
    }
}
