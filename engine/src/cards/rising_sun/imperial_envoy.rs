//! Five cards, a Buy and two Debt, however many cards came
//! (`docs/rules/cards/rising_sun.md`, Imperial Envoy).

use crate::card::prelude::*;

pub(crate) struct ImperialEnvoy;

impl Behavior for ImperialEnvoy {
    const ID: CardId = id::IMPERIAL_ENVOY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, ImperialEnvoy>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 5);
    p.add_buys(1);
    p.take_debt(2);
}

frames!(ImperialEnvoy => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn ready(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Imperial Envoy"]);
        g.arrange(P0, &[id::IMPERIAL_ENVOY], top, discard, &[]);
        g.action_phase();
        g
    }

    /// RisingSun-2024 p.5: five cards, a Buy and two Debt each play.
    #[test]
    fn each_way_of_playing_it_takes_two_debt_each_play() {
        for &host in Host::of(id::IMPERIAL_ENVOY) {
            let mut g = hosted(host, id::IMPERIAL_ENVOY, &[], &[]);
            host.again(&mut g);
            let n = host.plays();
            let got = (g.debt(P0), g.size(Loc::Hand(P0)), g.buys() as u16);
            assert_eq!(got, (2 * u32::from(n), 5 * n, 1 + n), "{host:?}");
        }
    }

    #[test]
    fn the_debt_is_whole_however_few_cards_come() {
        let mut g = ready(&[id::GOLD], &[id::SILVER, id::DUCHY]);
        g.set_debt(P0, 1);
        g.play(id::IMPERIAL_ENVOY);
        assert_eq!((g.debt(P0), g.size(Loc::Hand(P0)), g.buys()), (3, 3, 2));
        let mut g = Game::new(&["Imperial Envoy"]);
        g.arrange(P0, &[id::IMPERIAL_ENVOY, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::IMPERIAL_ENVOY);
        assert_eq!((g.debt(P0), g.size(Loc::Hand(P0)), g.buys()), (2, 1, 2));
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_takes_the_debt() {
        let mut g = possessed(&["Imperial Envoy"], &[id::IMPERIAL_ENVOY], &[id::COPPER; 8]);
        g.play(id::IMPERIAL_ENVOY);
        assert_eq!((g.debt(P0), g.debt(P1), g.size(Loc::Hand(P1)), g.buys()), (2, 0, 5, 2));
    }

    #[test]
    fn the_other_player_does_not_learn_what_was_drawn() {
        unseen(P1, holding(&["Imperial Envoy"], id::IMPERIAL_ENVOY, 5), &[card(id::IMPERIAL_ENVOY)]);
    }
}
