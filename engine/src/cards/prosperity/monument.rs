//! Two coins and a victory token (Prosperity-2022 p.6). In a possessed turn the token stays with
//! the possessed player, whose turn it is.

use crate::card::prelude::*;

pub(crate) struct Monument;

impl Behavior for Monument {
    const ID: CardId = id::MONUMENT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Monument>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.add_vp(me.owner(), 1);
}

frames!(Monument => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Monument", "Throne Room", "Royal Carriage", "Overlord", "Band of Misfits", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[], &[], &[]);
        g.action_phase();
        g
    }

    fn got(g: &Game) -> (u16, [i16; 2]) {
        (g.coins(), g.vp_tokens())
    }

    /// Prosperity-2022 p.6: two coins and a token, which counts at the end; twice under Throne
    /// Room.
    #[test]
    fn gives_two_coins_and_a_token() {
        let mut g = ready(&[id::MONUMENT]);
        let before = g.vp()[0];
        g.play(id::MONUMENT);
        assert_eq!((got(&g), g.vp()[0]), ((2, [1, 0]), before + 1));
        let mut g = ready(&[id::THRONE_ROOM, id::MONUMENT]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MONUMENT));
        assert_eq!(got(&g), (4, [2, 0]));
    }

    /// Band of Misfits and Overlord play it from the Supply; Royal Carriage plays it again.
    #[test]
    fn under_command_cards_and_royal_carriage() {
        for command in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = ready(&[command]);
            g.play(command);
            g.step(card(id::MONUMENT));
            assert_eq!(got(&g), (2, [1, 0]), "{}", command.name());
        }
        let mut g = ready(&[id::MONUMENT]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::MONUMENT);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(got(&g), (4, [2, 0]));
    }

    /// The possessed player keeps the token (Dominion-Alchemy-Rules p.5: only Debt goes over).
    #[test]
    fn in_a_possessed_turn_the_possessed_player_gets_the_token() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::MONUMENT], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::MONUMENT);
        assert_eq!(got(&g), (2, [0, 1]));
    }
}
