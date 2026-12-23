//! A Project: one more Action at the start of each of its owner's turns
//! (Dominion-Renaissance-Rules p.8).

use crate::card::prelude::*;

pub(crate) struct Barracks;

impl Behavior for Barracks {
    const ID: CardId = id::BARRACKS;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Owned, optional: false, fire }];
}

fn fire(h: Hook<'_, Barracks>, _: Fired) {
    h.plan().add_actions(1);
}

frames!(Barracks => enum Frame {});

/// The rules of every Project: buying one, and the start of the turn with several.
#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::view::Entry;

    const PROJECTS: [&str; 3] = ["Barracks", "Fair", "Sewers"];

    fn game(piles: &[&str], rules: Rules) -> Game {
        Game::of(Kingdom::from_names(piles, &PROJECTS).expect("cards the loop runs"), rules, 23)
    }

    /// P0 at its Buy decision with twelve coins and `buys` Buys.
    fn rich(buys: u8) -> Game {
        let mut g = game(&["Village"], Rules::default());
        g.buy_phase(P0, &[id::GOLD; 4]);
        g.set_buys(buys);
        g
    }

    /// A Project takes a Buy and its cost, moves no card, and does nothing in the turn that buys
    /// it; from its buyer's next turn on it acts, and never for the other player.
    #[test]
    fn a_project_costs_a_buy_and_coins_and_acts_from_its_owner_s_next_turn() {
        for (project, cost, more) in [(id::BARRACKS, 6, (1, 0)), (id::FAIR, 4, (0, 1))] {
            let mut g = rich(2);
            let (actions, trash, supply) = (g.actions(), g.size(Loc::Trash), g.size(Loc::Supply));
            g.step(card(project));
            assert_eq!((g.coins(), g.buys(), g.actions()), (12 - cost, 1, actions), "{}", project.name());
            assert_eq!((g.size(Loc::Trash), g.size(Loc::Supply)), (trash, supply));
            assert_eq!((g.projects(P0), g.projects(P1)), (vec![project], vec![]));
            assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)), "no Treasure after it");
            for (p, (a, b)) in [(P1, (0, 0)), (P0, more), (P1, (0, 0)), (P0, more)] {
                g.next_turn();
                assert_eq!((g.turn().0, g.actions(), g.buys()), (p, 1 + a, 1 + b), "{}", project.name());
            }
        }
    }

    /// One cube a player on a Project, and two cubes for the whole game however many Projects are
    /// in it. The other player's cubes are their own.
    #[test]
    fn a_player_buys_each_project_once_and_two_in_all() {
        let mut g = rich(5);
        g.add_coins(20);
        g.step(card(id::BARRACKS));
        g.refused(card(id::BARRACKS));
        g.accepted(&[card(id::FAIR), card(id::SEWERS)]);
        g.step(card(id::SEWERS));
        for c in [id::BARRACKS, id::SEWERS, id::FAIR] {
            g.refused(card(c));
        }
        g.buy_phase(P1, &[id::GOLD; 4]);
        g.accepted(&PROJECTS.map(|n| card(CardId::by_name(n).expect("a card"))));
        g.step(card(id::BARRACKS));
        assert_eq!((g.projects(P0), g.projects(P1)), (vec![id::BARRACKS, id::SEWERS], vec![id::BARRACKS]));
    }

    /// Debt keeps a player from buying a Project as from buying a card; so does a coin too few, and
    /// a turn with no Buy left. A Highway lowers no Project's cost.
    #[test]
    fn debt_coins_and_buys_limit_a_project_and_no_card_makes_it_cheaper() {
        let mut g = rich(2);
        g.set_debt(P0, 1);
        g.refused(card(id::FAIR));
        g.step(Choice::PAY_DEBT);
        g.step(card(id::FAIR));
        assert_eq!((g.debt(P0), g.coins(), g.projects(P0)), (0, 7, vec![id::FAIR]));

        let mut g = game(&["Highway"], Rules::default());
        g.arrange(P0, &[id::HIGHWAY, id::GOLD, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::HIGHWAY);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 5);
        g.refused(card(id::BARRACKS));
        g.accepted(&[card(id::GOLD)]);
        g.add_coins(1);
        g.accepted(&[card(id::BARRACKS)]);
    }

    /// Q-0203: in a possessed turn the possessor decides, the possessed player pays and has the
    /// cube, and the Projects that act are the possessed player's.
    #[test]
    fn a_project_bought_in_a_possessed_turn_is_the_possessed_player_s() {
        let mut g = game(&["Possession"], Rules::default());
        g.own(P0, id::BARRACKS);
        g.own(P1, id::FAIR);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GOLD, id::GOLD], &[id::COPPER; 20], &[], &[]);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.actor()), (P1, TurnKind::Possessed, Some(P0)));
        assert_eq!((g.actions(), g.buys()), (1, 2), "P1's Fair and not P0's Barracks");
        g.step(Choice::Mode(0));
        g.step(card(id::BARRACKS));
        assert_eq!((g.projects(P0), g.projects(P1)), (vec![id::BARRACKS], vec![id::BARRACKS, id::FAIR]));
        assert_eq!((g.coins(), g.buys()), (0, 1));
        g.next_turn();
        g.step(card(id::FAIR));
        assert_eq!((g.turn().0, g.actions(), g.buys()), (P1, 2, 2), "P1's own turn");
        g.next_turn();
        assert_eq!((g.turn().0, g.actions(), g.buys()), (P0, 2, 1));
    }

    /// An extra turn has a start too.
    #[test]
    fn a_project_acts_at_the_start_of_an_outpost_turn() {
        let mut g = game(&["Outpost"], Rules::default());
        g.own(P0, id::BARRACKS);
        g.arrange(P0, &[id::OUTPOST], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, g.actions()), (TurnKind::Outpost, 2));
    }

    /// Two Projects and a Caravan at one start of turn: their owner picks the order, each acts once
    /// whatever the order, and the window offers no Stop. With `auto_single` off the last is asked
    /// too.
    #[test]
    fn the_owner_orders_two_projects_and_a_duration_and_each_acts_once() {
        let all = [id::BARRACKS, id::FAIR, id::CARAVAN];
        for auto_single in [true, false] {
            for (i, j) in [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)] {
                let mut g = game(&["Caravan"], Rules { auto_single });
                g.own(P0, id::BARRACKS);
                g.own(P0, id::FAIR);
                g.arrange(P0, &[id::CARAVAN], &[id::SILVER; 12], &[], &[]);
                g.action_phase();
                g.play(id::CARAVAN);
                g.next_turn();
                g.next_turn();
                let mut left = all.to_vec();
                for c in [all[i], all[j]] {
                    assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Start), 1)));
                    let legal = g.legal();
                    assert!(legal.len() == left.len() && left.iter().all(|&c| legal.contains(&card(c))), "{legal:?}");
                    g.step(card(c));
                    left.retain(|&l| l != c);
                }
                if !auto_single {
                    g.step(card(left[0]));
                }
                assert_ne!(g.asks().map(|a| a.2), Some(1), "the window has closed");
                assert_eq!((g.actions(), g.buys(), g.size(Loc::Hand(P0))), (2, 2, 6), "{i} {j}");
            }
        }
    }

    /// The purchase is in both players' logs, and the cube in both players' observations. P1 does
    /// not tell a Gold from a Silver P0 keeps, before the purchase or after it, and does tell a
    /// cube from none and one player's from the other's.
    #[test]
    fn each_player_sees_the_purchase_and_the_cube() {
        let [mut a, mut b] = [(id::DUCHY, id::PROVINCE), (id::PROVINCE, id::DUCHY)].map(|(x, y)| {
            let mut g = game(&["Village"], Rules::default());
            g.arrange(P0, &[id::GOLD, id::GOLD, x], &[&[y][..], &[id::COPPER; 8]].concat(), &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(P0, Phase::Buy);
            // A second Buy: the Clean-up, which shows the hand, does not follow the purchase.
            g.set_buys(2);
            g
        });
        let mut c = game(&["Village"], Rules::default());
        c.buy_phase(P0, &[id::GOLD, id::GOLD]);
        assert!(a.s.observe(P1) == b.s.observe(P1) && a.s.observe(P0) != b.s.observe(P0));
        for p in [P0, P1] {
            let mut own = c;
            own.own(p, id::FAIR);
            for viewer in [P0, P1] {
                assert!(own.s.observe(viewer) != c.s.observe(viewer), "{viewer:?} and {p:?}'s cube");
                assert_eq!(own.s.observe(viewer).projects(p).collect::<Vec<_>>(), [id::FAIR]);
            }
        }
        let bought = Entry::Bought { player: P0, event: id::BARRACKS };
        for viewer in [P0, P1] {
            assert!(c.log_of_choice(card(id::BARRACKS), viewer).contains(&bought), "{viewer:?}");
        }
        a.step(card(id::BARRACKS));
        b.step(card(id::BARRACKS));
        assert!(a.s.observe(P1) == b.s.observe(P1));
        for viewer in [P0, P1] {
            assert_eq!(a.s.observe(viewer).projects(P0).collect::<Vec<_>>(), [id::BARRACKS]);
        }
    }
}
