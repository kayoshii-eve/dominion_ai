//! A Buy and a coin; for the rest of the turn every card costs a coin less, never below 0, as
//! under Highway, and each play counts (`docs/rules/cards/intrigue.md`).

use crate::card::prelude::*;

pub(crate) struct Bridge;

impl Behavior for Bridge {
    const ID: CardId = id::BRIDGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Bridge>, _me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(1);
    p.lower_costs(1);
}

frames!(Bridge => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Bridge", "Highway", "Throne Room", "Ironworks", "Lost City"];

    fn cost(g: &Game, c: CardId) -> u8 {
        g.s.cost_of(g.slot(c)).coins
    }

    #[test]
    fn each_way_of_playing_it_counts_each_play() {
        for &host in Host::of(id::BRIDGE) {
            let mut g = hosted(host, id::BRIDGE, &[], &[]);
            host.again(&mut g);
            let n = host.plays();
            let got = (g.buys() as u16, g.coins(), cost(&g, id::PROVINCE) as u16, cost(&g, id::COPPER));
            assert_eq!(got, (1 + n, n, 8 - n, 0), "{host:?}");
        }
    }

    /// Two Bridges and a Highway take three coins off every card; a Silver is then free, and the
    /// next turn pays the printed costs.
    #[test]
    fn it_adds_to_highway_stops_at_zero_and_ends_with_the_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::HIGHWAY, id::THRONE_ROOM, id::BRIDGE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::HIGHWAY);
        g.play(id::THRONE_ROOM);
        g.step(card(id::BRIDGE));
        let now = [id::PROVINCE, id::ESTATE, id::COPPER, id::LOST_CITY].map(|c| cost(&g, c));
        assert_eq!(now, [5, 0, 0, 2]);
        g.next_turn();
        assert_eq!([id::PROVINCE, id::ESTATE].map(|c| cost(&g, c)), [8, 2]);
    }

    /// Ironworks' limit is the cost of the moment: Lost City (5) after a Bridge.
    #[test]
    fn an_effect_that_reads_a_cost_reads_the_lowered_one() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::BRIDGE, id::IRONWORKS], &[id::COPPER; 8], &[], &[]);
        g.set_actions(2);
        g.action_phase();
        g.play(id::BRIDGE);
        g.play(id::IRONWORKS);
        g.step(card(id::LOST_CITY));
        assert_eq!(g.count(Loc::Discard(P0), id::LOST_CITY), 1);
    }

    #[test]
    fn in_a_possessed_turn_both_players_cards_cost_less() {
        let mut g = possessed(&["Bridge"], &[id::BRIDGE], &[id::COPPER; 8]);
        g.play(id::BRIDGE);
        assert_eq!((g.coins(), g.buys(), cost(&g, id::PROVINCE)), (1, 2, 7));
    }

    /// Its coin pays one Debt of two, and with no coins left the turn ends in the step of the
    /// payment: the next one, begun in that step, has the printed costs.
    #[test]
    fn a_turn_that_ends_in_its_step_takes_the_cut_along() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::BRIDGE], &[id::ESTATE; 8], &[], &[]);
        g.action_phase();
        g.set_debt(P0, 2);
        let turn = g.turn().2;
        g.play(id::BRIDGE);
        assert_eq!((g.turn().2, cost(&g, id::PROVINCE)), (turn, 7));
        g.step(Choice::PAY_DEBT);
        assert!(g.turn().2 > turn, "the turn ends in the step");
        assert_eq!((g.debt(P0), cost(&g, id::PROVINCE), g.coins()), (1, 8, 0));
    }
}
