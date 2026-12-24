//! One card, one Action and one Favor. The Favor comes last, so an Ally that acts on the draw's
//! shuffle cannot be paid with it (Allies-2023 p.6, p.11).

use crate::card::prelude::*;

pub(crate) struct Underling;

impl Behavior for Underling {
    const ID: CardId = id::UNDERLING;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Underling>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_favors(me.owner(), 1);
}

frames!(Underling => enum Frame {});

/// Favors, and the Ally that comes with a Liaison.
#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};

    #[test]
    fn it_draws_a_card_and_gives_an_action_and_a_favor_each_time_it_is_played() {
        for &host in Host::of(id::UNDERLING) {
            let mut g = hosted(host, id::UNDERLING, &[], &[id::GOLD, id::GOLD]);
            // Stop the Ally's windows; a Royal Carriage is called in the one after the play.
            host.again(&mut g);
            while g.asks().is_some_and(|a| a.2 == 1) {
                g.step(Choice::Stop);
            }
            let plays = host.plays();
            assert_eq!(g.favors(), [1 + plays, 1], "{host:?}");
            assert_eq!(u16::from(g.count(Loc::Hand(P0), id::GOLD)), plays, "{host:?}");
        }
    }

    /// The Way in place of the instructions gives no Favor.
    #[test]
    fn a_way_used_in_its_place_gives_no_favor() {
        let k = Kingdom::from_names(&["Underling"], &["Way of the Ox", "Cave Dwellers"]).expect("cards the loop runs");
        let mut g = Game::of(k, Rules::default(), 7);
        g.arrange(P0, &[id::UNDERLING], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::UNDERLING);
        g.step(card(id::WAY_OF_THE_OX));
        assert_eq!((g.favors(), g.actions()), ([1, 1], 2));
    }

    /// In a possessed turn the Favor is the possessed player's.
    #[test]
    fn in_a_possessed_turn_the_possessed_player_gets_the_favor() {
        let mut g = possessed(&["Underling"], &[id::UNDERLING], &[id::COPPER; 8]);
        g.play(id::UNDERLING);
        assert_eq!(g.favors(), [1, 2]);
    }

    /// With a Liaison, in the piles or as Way of the Mouse's card, a game has one Ally and each
    /// player one Favor; without one neither. The Ally can be named before the Mouse's card is.
    #[test]
    fn a_game_has_one_ally_exactly_when_it_has_a_liaison() {
        let start = |k: &Kingdom| k.start(Rules::default(), &mut crate::chance::Rng::new(3));
        let made = |piles: &[&str], l: &[&str]| Kingdom::from_names(piles, l).expect("a kingdom that can be completed");
        let refused =
            |k: &Kingdom, c: CardId| assert!(matches!(start(k), Err(SetupError::Ally { card, .. }) if card == c));
        refused(&made(&["Underling"], &[]), id::UNDERLING);
        refused(&made(&["Village"], &["Cave Dwellers"]), id::CAVE_DWELLERS);
        let two = Kingdom::from_names(&["Underling"], &["Cave Dwellers", "Coastal Haven"]);
        assert!(matches!(two, Err(SetupError::Ally { card: id::COASTAL_HAVEN, .. })), "{two:?}");
        let favors = |k: &Kingdom| start(k).map(|s| [s.favors(P0), s.favors(P1)]);
        assert_eq!(favors(&made(&["Underling"], &["Cave Dwellers"])), Ok([1, 1]));
        assert_eq!(favors(&made(&["Village"], &[])), Ok([0, 0]));
        let mouse = |l: &[&str]| made(&["Village"], l).with_mouse("Underling").expect("a card the Way accepts");
        refused(&mouse(&["Way of the Mouse"]), id::UNDERLING);
        assert_eq!(favors(&mouse(&["Way of the Mouse", "Cave Dwellers"])), Ok([1, 1]));
    }

    /// Both players see both players' Favors.
    #[test]
    fn favors_are_public() {
        let mut g = Game::new(&["Underling"]);
        let before = [P0, P1].map(|v| g.s.observe(v));
        g.set_favors(P1, 4);
        for (v, old) in [P0, P1].into_iter().zip(before) {
            let now = g.s.observe(v);
            assert!(now != old && (now.favors(P0), now.favors(P1)) == (1, 4), "{v:?}");
        }
    }
}
