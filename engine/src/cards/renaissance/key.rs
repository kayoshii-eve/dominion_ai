//! An Artifact: a coin at the start of each of its holder's turns (Dominion-Renaissance-Rules
//! p.7). The card that gives it, Treasurer, does not run yet: no game has it, and its tests put it
//! in a player's hands. It is the one Artifact that acts through a window.

use crate::card::prelude::*;

pub(crate) struct Key;

impl Behavior for Key {
    const ID: CardId = id::KEY;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Held(Held::Artifact(Artifact::Key)), optional: false, fire }];
}

fn fire(h: Hook<'_, Key>, _: Fired) {
    h.plan().add_coins(1);
}

frames!(Key => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::cards::Impl;
    use crate::ids::Artifact;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::Step;

    /// Its holder has a coin at the start of each turn, whoever took it last; the other player has
    /// none, and with a Project the holder picks the order.
    #[test]
    fn its_holder_starts_each_turn_with_a_coin() {
        let k = Kingdom::from_names(&["Village"], &["Barracks"]).expect("cards the loop runs");
        let mut g = Game::of(k, Rules::default(), 5);
        g.give(P1, Artifact::Key);
        for (p, coins) in [(P1, 1), (P0, 0), (P1, 1)] {
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (p, coins));
        }
        g.run_steps(&[Step::TakeArtifact { player: P0, artifact: Artifact::Key }]);
        g.own(P0, id::BARRACKS);
        g.next_turn();
        let legal = g.legal();
        assert_eq!(legal.len(), 2);
        assert!([id::KEY, id::BARRACKS].iter().all(|&c| legal.contains(&card(c))), "{legal:?}");
        g.step(card(id::KEY));
        assert_eq!((g.turn().0, g.coins(), g.actions()), (P0, 1, 2));
        g.next_turn();
        assert_eq!((g.turn().0, g.coins()), (P1, 0), "P0 took it");
    }

    /// A window marks "the Artifact has acted" with one bit (`turn::ARTIFACT_USED`).
    #[test]
    fn no_two_artifacts_act_at_one_time() {
        let triggers =
            |a: Artifact| Impl::of(a.card()).into_iter().flat_map(|i| (0..).map_while(move |n| i.trigger(n)));
        let mut times: Vec<_> = Artifact::ALL.into_iter().flat_map(triggers).map(|t| t.when as u8).collect();
        let all = times.len();
        times.sort_unstable();
        times.dedup();
        assert_eq!((times.len(), all > 0), (all, true));
    }
}
