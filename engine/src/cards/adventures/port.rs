//! Played: one card, two more Actions. Gained, it brings a second Port, which brings none
//! (Dominion-Adventures-Rules p.14, the supplied page on the 2022 errata).

use crate::card::prelude::*;

pub(crate) struct Port;

impl Behavior for Port {
    const ID: CardId = id::PORT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Port>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
}

fn gained(h: Hook<'_, Port>, f: Fired) {
    if let Some(port) = f.moved {
        h.plan().gain_plain(f.player, port, GainTo::Discard);
    }
}

frames!(Port => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Port", "Workshop", "Artisan", "Possession", "Throne Room"];

    fn working(hand: &[CardId], left: u8) -> Game {
        let mut g = Game::new(&PILES);
        g.drain(id::PORT, g.count(Loc::Supply, id::PORT) - left);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g
    }

    #[test]
    fn port_gives_a_card_and_two_actions() {
        let mut g = Game::new(&PILES);
        assert_eq!(g.count(Loc::Supply, id::PORT), 12, "the pile has twelve");
        g.arrange(P0, &[id::PORT], &[id::GOLD; 3], &[], &[]);
        g.action_phase();
        g.play(id::PORT);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions()), (1, 2));
    }

    /// Dominion-Adventures-Rules p.14 and the supplied page: gained, it brings one more, and that
    /// one none; the last card of the pile comes alone.
    #[test]
    fn a_gained_port_brings_one_more_and_no_third() {
        for (left, gained) in [(12, 2), (3, 2), (2, 2), (1, 1)] {
            let mut g = working(&[id::WORKSHOP], left);
            g.play(id::WORKSHOP);
            g.step(card(id::PORT));
            let now = (g.count(Loc::Supply, id::PORT), g.count(Loc::Discard(P0), id::PORT));
            assert_eq!(now, (left - gained, gained), "{left} left");
        }
    }

    /// Two gains bring two more: what marks the second Port belongs to its gain, not to the turn.
    #[test]
    fn each_gain_brings_its_own_second_port() {
        let mut g = working(&[id::THRONE_ROOM, id::WORKSHOP], 12);
        g.play(id::THRONE_ROOM);
        g.step(card(id::WORKSHOP));
        g.step(card(id::PORT));
        g.step(card(id::PORT));
        assert_eq!(g.count(Loc::Discard(P0), id::PORT), 4);
    }

    /// `docs/rules/turn-structure.md` W9: gained to the hand it brings the second one to the
    /// discard pile.
    #[test]
    fn gained_to_the_hand_it_brings_one_to_the_discard_pile() {
        let mut g = working(&[id::ARTISAN, id::COPPER], 12);
        g.play(id::ARTISAN);
        g.step(card(id::PORT));
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::ARTISAN), 1)));
        assert_eq!([Loc::Hand(P0), Loc::Discard(P0)].map(|at| g.count(at, id::PORT)), [1, 1]);
    }

    /// Dominion-Alchemy-Rules p.5: both Ports of a possessed turn go to the possessor.
    #[test]
    fn both_ports_of_a_possessed_turn_go_to_the_possessor() {
        let mut g = working(&[id::POSSESSION, id::COPPER], 12);
        g.arrange(P1, &[id::WORKSHOP, id::COPPER], &[id::COPPER; 7], &[], &[]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::WORKSHOP);
        g.step(card(id::PORT));
        assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::PORT)), [2, 0]);
    }

    /// Both gains are public and show nothing else.
    #[test]
    fn the_gains_show_nothing_of_the_hand() {
        let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::WORKSHOP, x], &[id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, pair, 0, playing(&[id::WORKSHOP, id::PORT]));
    }
}
