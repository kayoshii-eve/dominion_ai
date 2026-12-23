//! A Treasure and an Attack: two coins, and every other player gets their -1 Card token
//! (Dominion-Adventures-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct Relic;

impl Behavior for Relic {
    const ID: CardId = id::RELIC;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Relic>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Relic> for Hit {
    fn hit(self, h: Hook<'_, Relic>, _attacker: Me, victim: Player) {
        h.plan().give_minus_card(victim);
    }
}

frames!(Relic => enum Frame {
    then Each(EachOther<Hit>),
});
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::state::Tokens;

    const PILES: [&str; 6] = ["Relic", "Smithy", "Moat", "Library", "Jack of All Trades", "Throne Room"];
    const CARD: u8 = Tokens::MINUS_CARD;
    const COIN: u8 = Tokens::MINUS_COIN;

    fn marked(hand: &[CardId], top: &[CardId], marks: u8) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.set_tokens(P0, 0, 0, marks);
        g.action_phase();
        g
    }

    fn held(g: &Game) -> (u16, u8) {
        (g.size(Loc::Hand(P0)), g.tokens(P0).2)
    }

    #[test]
    fn relic_gives_two_coins_and_the_other_player_the_token() {
        for moat in [false, true] {
            let mut g = marked(&[id::RELIC], &[id::COPPER; 5], 0);
            let other = if moat { id::MOAT } else { id::ESTATE };
            g.arrange(P1, &[other, id::COPPER, id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.until(P0, Phase::Treasure);
            g.play(id::RELIC);
            if moat {
                assert_eq!(g.asks().map(|a| a.0), Some(P1));
                g.step(card(id::MOAT));
            }
            assert_eq!((g.coins(), g.tokens(P1).2, g.tokens(P0).2), (2, if moat { 0 } else { CARD }, 0));
        }
    }

    /// Dominion-Adventures-Rules p.7: one card less from a draw of several, and the token goes.
    #[test]
    fn the_card_token_takes_one_card_from_one_draw() {
        let mut g = marked(&[id::THRONE_ROOM, id::SMITHY], &[id::COPPER; 9], CARD);
        g.play(id::THRONE_ROOM);
        g.play(id::SMITHY);
        assert_eq!(held(&g), (5, 0), "2 and then 3");
    }

    /// Q-0100: also with no card to draw.
    #[test]
    fn the_card_token_goes_at_a_draw_from_an_empty_deck() {
        let mut g = marked(&[id::SMITHY], &[], CARD);
        g.play(id::SMITHY);
        assert_eq!(held(&g), (0, 0));
    }

    #[test]
    fn the_card_token_takes_one_card_of_the_next_hand() {
        let mut g = marked(&[], &[id::COPPER; 12], CARD);
        g.next_turn();
        assert_eq!(held(&g), (4, 0));
    }

    /// Adventures 2022, p.5: a draw up to a number still reaches it.
    #[test]
    fn the_card_token_takes_nothing_from_a_draw_up_to_a_number() {
        for (by, upto) in [(id::LIBRARY, 7), (id::JACK_OF_ALL_TRADES, 5)] {
            let mut g = marked(&[by], &[id::COPPER; 12], CARD);
            g.play(by);
            while g.asks().is_some_and(|a| a.1 == Asker::Card(by)) {
                g.step(g.legal()[0]);
            }
            assert_eq!(held(&g), (upto, 0), "{}", by.name());
        }
    }

    /// Dominion-Adventures-Rules p.7: the next coins are one less, whatever gives them; no coin
    /// leaves the token.
    #[test]
    fn the_coin_token_takes_one_coin_once() {
        let mut g = marked(&[id::RELIC, id::SILVER], &[id::COPPER; 5], COIN);
        g.until(P0, Phase::Treasure);
        g.play(id::RELIC);
        assert_eq!((g.coins(), g.tokens(P0).2), (1, 0));
        g.play(id::SILVER);
        assert_eq!(g.coins(), 3);
        let mut g = marked(&[id::COPPER, id::COPPER], &[id::COPPER; 5], COIN);
        g.until(P0, Phase::Treasure);
        g.play(id::COPPER);
        assert_eq!((g.coins(), g.tokens(P0).2), (0, 0));
        g.play(id::COPPER);
        assert_eq!(g.coins(), 1);
    }

    #[test]
    fn a_coffers_under_the_coin_token_gives_no_coin() {
        let mut g = marked(&[], &[id::COPPER; 5], COIN);
        g.set_tokens(P0, 1, 0, COIN);
        g.step(Choice::SPEND_COFFERS);
        assert_eq!((g.coins(), g.tokens(P0)), (0, (0, 0, 0)));
    }

    /// The token acts on a card played from the Supply, by an Estate and by a Way's card as on any
    /// play, and in a possessed turn it is the possessed player's.
    #[test]
    fn the_card_token_acts_on_every_kind_of_play() {
        let token = crate::turn::Step::Counter(crate::turn::Counter::MinusCard(P0));
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = Game::new(&["Smithy", by.name()]);
            g.arrange(P0, &[by], &[id::GOLD; 6], &[], &[]);
            g.set_tokens(P0, 0, 0, CARD);
            g.action_phase();
            g.play(by);
            if g.asks().is_some_and(|a| a.1 == Asker::Card(by)) {
                g.play(id::SMITHY);
            }
            assert_eq!(held(&g), (2, 0), "{}", by.name());
        }
        let mut g = Game::inheriting(id::HAMLET, &[id::ESTATE], &[id::GOLD; 3]);
        g.run_steps(&[token]);
        g.play(id::ESTATE);
        assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 0, "Inheritance");
        assert_eq!(g.tokens(P0).2, 0);
        let mut g = Game::mouse(&["Village", "Moat"], "Hamlet", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &[id::GOLD; 3], &[], &[]);
        g.set_tokens(P0, 0, 0, CARD);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.tokens(P0).2), (0, 0), "the Mouse");
        let mut g = possessed(&PILES, &[id::SMITHY], &[id::COPPER; 6]);
        g.set_tokens(P1, 0, 0, CARD);
        g.play(id::SMITHY);
        assert_eq!((g.size(Loc::Hand(P1)), g.tokens(P1).2), (2, 0));
    }

    /// Reckless follows Smithy twice: the token takes one card of the first draw only. A Royal
    /// Carriage's second play draws in full.
    #[test]
    fn the_card_token_under_reckless_and_royal_carriage() {
        let mut g = Game::traits(&["Smithy"], &["Reckless"], &[("Reckless", "Smithy")]);
        g.arrange(P0, &[id::SMITHY], &[id::GOLD; 8], &[], &[]);
        g.set_tokens(P0, 0, 0, CARD);
        g.action_phase();
        g.play(id::SMITHY);
        assert_eq!(held(&g), (5, 0));
        let mut g = Game::with_carriage("Smithy", &[id::SMITHY], &[id::GOLD; 8]);
        g.set_tokens(P0, 0, 0, CARD);
        g.play(id::SMITHY);
        g.call_carriage();
        assert_eq!(held(&g), (5, 0));
    }

    /// What the other player sees of a draw under the token is the number of cards.
    #[test]
    fn a_draw_under_the_token_stays_private() {
        let [mut a, mut b] = drawing(&PILES, id::SMITHY, 3);
        for g in [&mut a, &mut b] {
            g.set_tokens(P0, 0, 0, CARD);
        }
        alike(P1, [a, b], 1, |g| {
            if g.asks().is_some_and(|a| a.1 == Asker::Turn(Phase::Action)) && g.size(Loc::Hand(P0)) == 7 {
                card(id::SMITHY)
            } else {
                Choice::Stop
            }
        });
    }
}
