//! Three cards, an Action and three Debt, whether or not the cards came
//! (`docs/rules/cards/rising_sun.md`, Root Cellar).

use crate::card::prelude::*;

pub(crate) struct RootCellar;

impl Behavior for RootCellar {
    const ID: CardId = id::ROOT_CELLAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RootCellar>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.add_actions(1);
    p.take_debt(3);
}

frames!(RootCellar => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn ready(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Root Cellar", "Village"]);
        g.arrange(P0, &[id::ROOT_CELLAR, id::VILLAGE], top, discard, &[]);
        g.action_phase();
        g
    }

    /// RisingSun-2024 p.6: three cards, an Action and three Debt each play, also with Debt held.
    #[test]
    fn each_way_of_playing_it_takes_three_debt_each_play() {
        for &host in Host::of(id::ROOT_CELLAR) {
            let mut g = hosted(host, id::ROOT_CELLAR, &[], &[]);
            host.again(&mut g);
            let n = host.plays();
            assert_eq!((g.debt(P0), g.size(Loc::Hand(P0))), (3 * u32::from(n), 3 * n), "{host:?}");
        }
        let mut g = Game::mouse(&["Village"], "Root Cellar", Default::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.set_debt(P0, 5);
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.debt(P0), g.size(Loc::Hand(P0))), (8, 3));
    }

    #[test]
    fn a_short_deck_is_shuffled_and_the_debt_comes_with_no_card() {
        let mut g = ready(&[id::GOLD], &[id::SILVER, id::DUCHY, id::ESTATE]);
        g.play(id::ROOT_CELLAR);
        assert_eq!((g.debt(P0), g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD)), (3, 4, 1));
        let mut g = ready(&[], &[]);
        g.play(id::ROOT_CELLAR);
        assert_eq!((g.debt(P0), g.size(Loc::Hand(P0)), g.actions()), (3, 1, 1));
    }

    /// Debt stops no Action and every purchase; a coin pays one.
    #[test]
    fn with_debt_actions_go_on_and_nothing_is_bought() {
        let mut g = ready(&[id::SILVER, id::GOLD, id::GOLD], &[]);
        g.play(id::ROOT_CELLAR);
        g.play(id::VILLAGE);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        assert_eq!(g.legal(), [Choice::Stop, Choice::PAY_DEBT]);
        for _ in 0..3 {
            g.step(Choice::PAY_DEBT);
        }
        assert!(g.legal().contains(&Choice::Card(id::DUCHY)), "8 coins less 3");
    }

    /// Possession: the possessor takes the Debt, and cannot pay it in that turn.
    #[test]
    fn in_a_possessed_turn_the_possessor_takes_the_debt() {
        let mut g = possessed(&["Root Cellar"], &[id::ROOT_CELLAR], &[id::COPPER; 8]);
        g.play(id::ROOT_CELLAR);
        assert_eq!((g.debt(P0), g.debt(P1), g.size(Loc::Hand(P1))), (3, 0, 3));
        g.add_coins(2);
        assert!(!g.legal().contains(&Choice::PAY_DEBT));
    }

    #[test]
    fn the_other_player_does_not_learn_what_was_drawn() {
        unseen(P1, holding(&["Root Cellar"], id::ROOT_CELLAR, 3), &[card(id::ROOT_CELLAR)]);
    }
}
