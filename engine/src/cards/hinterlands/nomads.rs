//! A Buy and two coins; gained or trashed, two coins more (Hinterlands-2022 p.5). Only the coins
//! of the player whose turn it is are counted: the other player cannot spend them, and they only
//! take that player's -1 coin token.

use crate::card::prelude::*;

pub(crate) struct Nomads;

impl Behavior for Nomads {
    const ID: CardId = id::NOMADS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] = &[
        Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: paid },
        Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: paid },
    ];
}

fn play(h: Hook<'_, Nomads>, _me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(2);
}

fn paid(h: Hook<'_, Nomads>, f: Fired) {
    if f.player == h.state().turn_player() {
        h.plan().add_coins(2);
    } else {
        h.plan().coins_out_of_turn(f.player);
    }
}

frames!(Nomads => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Nomads", "Chapel", "Swindler"];

    #[test]
    fn each_way_of_playing_it_pays_each_play() {
        for &host in Host::of(id::NOMADS) {
            let mut g = hosted(host, id::NOMADS, &[], &[]);
            host.again(&mut g);
            let n = host.plays();
            assert_eq!((g.buys() as u16, g.coins()), (1 + n, 2 * n), "{host:?}");
        }
    }

    #[test]
    fn bought_it_gives_two_coins_back() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.buy_phase(P0, &[id::COPPER]);
        g.add_coins(4);
        g.set_buys(2);
        g.step(card(id::NOMADS));
        assert_eq!((g.coins(), g.buys()), (3, 1));
    }

    #[test]
    fn trashed_from_hand_it_pays() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CHAPEL, id::NOMADS, id::ESTATE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::CHAPEL);
        g.step(card(id::NOMADS));
        assert_eq!((g.coins(), g.count(Loc::Trash, id::NOMADS)), (2, 1));
    }

    /// In the other player's turn the coins are nobody's to spend: the turn's player has the
    /// Swindler's two, whether P1 loses a Nomads or is given one.
    #[test]
    fn in_the_other_player_s_turn_the_coins_are_not_the_turn_player_s() {
        for (top, given) in [(id::NOMADS, id::NOMADS), (id::CHAPEL, id::CHAPEL), (id::SWINDLER, id::SWINDLER)] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::SWINDLER], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[], &[top; 2], &[], &[]);
            g.action_phase();
            g.play(id::SWINDLER);
            if g.asks().is_some_and(|a| a.1 == Asker::Card(id::SWINDLER)) {
                g.step(card(given));
            }
            assert_eq!(g.coins(), 2, "{top:?}");
        }
    }

    /// The -1 coin token takes one of the two coins; in the other player's turn it goes too.
    #[test]
    fn its_coins_take_the_minus_coin_token() {
        use crate::state::Tokens;
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CHAPEL, id::NOMADS, id::ESTATE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.set_tokens(P0, 0, 0, Tokens::MINUS_COIN);
        g.play(id::CHAPEL);
        g.step(card(id::NOMADS));
        g.close(id::CHAPEL);
        assert_eq!((g.coins(), g.tokens(P0).2), (1, 0));
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::SWINDLER], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::NOMADS; 2], &[], &[]);
        g.action_phase();
        g.set_tokens(P1, 0, 0, Tokens::MINUS_COIN);
        g.play(id::SWINDLER);
        assert_eq!((g.coins(), g.tokens(P1).2), (2, 0));
    }

    /// Possession gives the gain to the possessor, so the possessed turn has no coins from it.
    #[test]
    fn a_gain_in_a_possessed_turn_pays_the_possessor_nothing_to_spend() {
        let mut g = possessed(&["Nomads"], &[id::NOMADS], &[id::COPPER; 8]);
        g.play(id::NOMADS);
        g.buy_phase(P1, &[id::COPPER]);
        g.add_coins(1);
        g.step(card(id::NOMADS));
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::NOMADS)), (0, 1));
    }

    /// The possessed player trashes in their own turn, so the coins are the turn's.
    #[test]
    fn trashed_in_a_possessed_turn_it_pays_that_turn() {
        let mut g = possessed(&PILES, &[id::CHAPEL, id::NOMADS], &[id::COPPER; 8]);
        g.play(id::CHAPEL);
        g.step(card(id::NOMADS));
        g.close(id::CHAPEL);
        assert_eq!(g.coins(), 2);
    }

    /// Two trashed at once pay each.
    #[test]
    fn two_trashed_together_pay_four() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CHAPEL, id::NOMADS, id::NOMADS], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::CHAPEL);
        g.step(card(id::NOMADS));
        g.step(card(id::NOMADS));
        g.close(id::CHAPEL);
        assert_eq!((g.coins(), g.count(Loc::Trash, id::NOMADS)), (4, 2));
    }
}
