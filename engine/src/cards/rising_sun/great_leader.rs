//! A Prophecy: once it has come true, each play of an Action card gives an Action after it is
//! resolved, the play of the Omen that took the last Sun too (RisingSun-2024 p.8, Q-0225).

use crate::card::prelude::*;

pub(crate) struct GreatLeader;

impl Behavior for GreatLeader {
    const ID: CardId = id::GREAT_LEADER;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::ActionResolved, live: Live::Table, optional: false, fire }];
    const WANTS: Option<WantsFn> = Some(wants);
}

/// An Action still in play or not, one that a card played where it lies too.
fn wants(s: &State, f: &Fired) -> bool {
    f.play.is_some_and(|p| s.types_of(p.card()).has(Types::ACTION))
}

fn fire(h: Hook<'_, GreatLeader>, _f: Fired) {
    h.plan().add_actions(1);
}

frames!(GreatLeader => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    fn ready(piles: &[&str], sun: u8, hand: &[CardId]) -> Game {
        let mut g = Game::new(&[&["Poet"], piles].concat());
        g.arrange(P0, hand, &[id::GOLD; 12], &[], &[]);
        g.action_phase();
        g.set_sun(sun);
        g
    }

    /// Nothing while a Sun is left. The Omen that takes the last one gives an Action too, after its own
    /// (Q-0225), and so does each Action after it; a Treasure does not.
    #[test]
    fn an_action_for_each_action_played_from_the_last_sun_on() {
        let mut g = ready(&["Village", "Smithy"], 2, &[id::POET, id::POET, id::SMITHY, id::VILLAGE]);
        g.play(id::POET);
        assert_eq!((g.sun(), g.actions()), (1, 1));
        g.play(id::POET);
        assert_eq!((g.sun(), g.actions()), (0, 2));
        g.play(id::SMITHY);
        assert_eq!(g.actions(), 2);
        g.play(id::VILLAGE);
        assert_eq!(g.actions(), 4);
        g.until(P0, Phase::Treasure);
        let before = g.actions();
        g.step(card(id::GOLD));
        assert_eq!(g.actions(), before);
    }

    /// Each play counts: both of a Throne Room and its own, the card a Band of Misfits plays where it lies
    /// and the Band's own, an Estate's and that of the card under its token, and a replay.
    #[test]
    fn each_play_gives_an_action() {
        for &host in Host::of(id::MOAT) {
            let mut g = hosted_after(&["Poet"], host, id::MOAT, &[], &[], |g| {
                g.set_sun(1);
                g.run_steps(&[Step::TakeSun { player: P0 }]);
                g.set_actions(1);
            });
            if host == Host::Carriage {
                g.accepted(&[card(id::GREAT_LEADER), card(id::ROYAL_CARRIAGE)]);
                g.step(card(id::ROYAL_CARRIAGE));
            }
            let plays = match host {
                Host::Hand => 1,
                Host::Throne => 3,
                Host::Carriage | Host::Overlord | Host::Misfits | Host::Estate => 2,
            };
            assert_eq!(g.actions(), plays, "{host:?}");
        }
    }

    /// The played card may have left play.
    #[test]
    fn an_action_that_trashed_itself_counts() {
        let mut g = ready(&["Mining Village"], 1, &[id::MINING_VILLAGE]);
        g.run_steps(&[Step::TakeSun { player: P0 }]);
        g.play(id::MINING_VILLAGE);
        g.step(Choice::Mode(1));
        assert_eq!((g.count(Loc::Trash, id::MINING_VILLAGE), g.actions()), (1, 3));
    }

    /// A replay takes the last Sun while the window of the first play is open: that play was resolved
    /// before, so the replay alone gives an Action (Q-0620).
    #[test]
    fn a_play_resolved_before_the_last_sun_gives_nothing() {
        let mut g = ready(&["Royal Carriage"], 2, &[id::POET]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::POET);
        g.step(card(id::ROYAL_CARRIAGE));
        // One of each Poet and one of the Prophecy.
        assert_eq!((g.sun(), g.actions()), (0, 3));
        assert_eq!(g.asks().map(|a| (a.0, a.2)), Some((P0, 0)));
    }

    /// Both players: the Prophecy came true in the other player's turn.
    #[test]
    fn it_works_for_the_player_who_did_not_take_the_sun() {
        let mut g = ready(&["Village"], 1, &[id::POET]);
        g.play(id::POET);
        g.arrange(P1, &[id::VILLAGE], &[id::COPPER; 8], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!((g.turn().0, g.actions()), (P1, 3));
    }
}
