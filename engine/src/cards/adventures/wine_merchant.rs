//! Goes to the Tavern mat, and at the end of a Buy phase with two coins left may be discarded from
//! there (`docs/rules/cards/adventures.md`, Wine Merchant).

use crate::card::prelude::*;

pub(crate) struct WineMerchant;

impl Behavior for WineMerchant {
    const ID: CardId = id::WINE_MERCHANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::BuyPhaseEnd, live: Live::TavernDiscard, optional: true, fire: discarded }];
    /// The coins are looked at and not spent, so the same two do for every copy.
    const WANTS: Option<WantsFn> = Some(|s, _| s.coins() >= 2);
}

fn play(h: Hook<'_, WineMerchant>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(4);
    p.to_tavern(me);
}

/// The discard is all of it.
fn discarded(_h: Hook<'_, WineMerchant>, _f: Fired) {}

frames!(WineMerchant => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WINE: Choice = Choice::Card(id::WINE_MERCHANT);
    const END: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Buy), 1));

    /// P0's Buy decision with `coins`, `n` Wine Merchants on the mat, and `piles` in the kingdom.
    fn ready(piles: &[&str], n: usize, coins: u16) -> Game {
        let mut g = Game::new(&[&["Wine Merchant"], piles].concat());
        g.arrange(P0, &[], &[id::COPPER; 5], &[], &[]);
        for _ in 0..n {
            g.to_mat(P0, id::WINE_MERCHANT);
        }
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.add_coins(coins);
        g.set_buys(3);
        g
    }

    fn mat(g: &Game) -> u8 {
        g.count(Loc::Tavern(P0), id::WINE_MERCHANT)
    }

    #[test]
    fn played_it_goes_to_the_mat_with_a_buy_and_four_coins() {
        let mut g = Game::new(&["Wine Merchant"]);
        g.arrange(P0, &[id::WINE_MERCHANT], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::WINE_MERCHANT);
        assert_eq!((g.buys(), g.coins(), mat(&g), g.size(Loc::InPlay(P0))), (2, 4, 1, 0));
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!(g.asks(), END, "the turn it was played in too");
    }

    /// Dominion-Adventures-Rules p.16: in a turn without a purchase, with two coins left; the same two
    /// for each copy, one at a time, and any may stay. It is no call: nothing comes into play.
    #[test]
    fn two_coins_left_let_every_copy_go() {
        for (coins, taken) in [(2, 0), (2, 1), (2, 2), (5, 2)] {
            let mut g = ready(&[], 2, coins);
            g.step(Choice::Stop);
            for left in (0..taken).rev() {
                assert_eq!((g.asks(), offered(&g.legal())), (END, vec![None, Some("Wine Merchant")]));
                g.step(WINE);
                assert_eq!(g.size(Loc::InPlay(P0)), 0);
                assert_eq!(g.seen(P1, Loc::Discard(P0), id::WINE_MERCHANT), taken - left);
            }
            if taken < 2 {
                g.step(Choice::Stop);
            }
            assert_eq!((g.turn().0, mat(&g)), (P1, 2 - taken));
        }
    }

    #[test]
    fn with_one_coin_left_it_stays() {
        let mut g = ready(&[], 1, 3);
        g.step(card(id::ESTATE));
        assert_eq!(g.coins(), 1);
        g.step(Choice::Stop);
        assert_eq!((g.turn().0, mat(&g)), (P1, 1));
    }

    /// Q-0181, the user's answer: a Coffers spent before the phase ends makes up the two.
    #[test]
    fn a_coffers_spent_before_the_end_counts() {
        let mut g = ready(&["Baker"], 1, 1);
        g.set_tokens(P0, 1, 0, 0);
        g.step(Choice::SPEND_COFFERS);
        assert_eq!((g.asks(), g.coins()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 2));
        g.step(Choice::Stop);
        assert_eq!((g.asks(), offered(&g.legal())), (END, vec![None, Some("Wine Merchant")]));
    }

    /// A Throne Room plays it twice and it goes to the mat once.
    #[test]
    fn played_twice_it_lies_on_the_mat_once() {
        let mut g = Game::new(&["Wine Merchant", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::WINE_MERCHANT], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(WINE);
        assert_eq!((g.buys(), g.coins(), mat(&g), g.count(Loc::InPlay(P0), id::WINE_MERCHANT)), (3, 8, 1, 0));
    }

    /// Debt paid in the window itself can leave fewer than two coins.
    #[test]
    fn debt_paid_in_the_window_can_close_it() {
        let mut g = ready(&[], 2, 2);
        g.set_debt(P0, 1);
        g.step(Choice::Stop);
        assert_eq!(g.asks(), END);
        g.step(WINE);
        assert_eq!((g.asks(), mat(&g)), (END, 1));
        g.step(Choice::PAY_DEBT);
        assert_eq!((g.turn().0, mat(&g)), (P1, 1));
    }

    /// `docs/rules/cards/empires.md`, Villa: a Buy phase that ends for the Action phase ends like any
    /// other, while it is still the phase; the next one ends again.
    #[test]
    fn each_end_of_a_buy_phase_offers_it() {
        let mut g = ready(&["Villa"], 2, 6);
        g.step(card(id::VILLA));
        assert_eq!((g.asks(), g.coins()), (END, 2));
        g.step(WINE);
        assert_eq!((g.asks(), mat(&g)), (END, 1));
        g.step(Choice::Stop);
        assert_eq!((g.asks(), g.actions()), (Some((P0, Asker::Turn(Phase::Action), 0)), 2));
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!((g.asks(), offered(&g.legal())), (END, vec![None, Some("Wine Merchant")]));
        g.step(WINE);
        assert_eq!((g.turn().0, mat(&g)), (P1, 0));
    }

    /// Gained in the Action phase a Villa ends no Buy phase.
    #[test]
    fn a_villa_of_the_action_phase_offers_it_nothing() {
        let mut g = ready(&["Villa", "Workshop"], 1, 5);
        g.to_hand(P0, id::WORKSHOP);
        g.action_phase();
        g.play(id::WORKSHOP);
        g.step(card(id::VILLA));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
    }

    /// The other player's copies wait for that player's own turn; in a possessed turn the possessor
    /// decides for the possessed player's.
    #[test]
    fn it_is_the_turns_player_whose_copies_go() {
        let mut g = ready(&[], 0, 5);
        g.to_mat(P1, id::WINE_MERCHANT);
        g.step(Choice::Stop);
        assert_eq!(g.turn().0, P1);

        let mut g = possessed(&["Wine Merchant"], &[id::GOLD], &[id::COPPER; 5]);
        g.to_mat(P0, id::WINE_MERCHANT);
        g.to_mat(P1, id::WINE_MERCHANT);
        g.until(P1, Phase::Buy);
        g.add_coins(2);
        g.step(Choice::Stop);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Turn(Phase::Buy), 1)), Some(P0)));
        g.step(WINE);
        assert_eq!((g.count(Loc::Discard(P1), id::WINE_MERCHANT), mat(&g)), (1, 1));
        assert_eq!(g.count(Loc::Tavern(P1), id::WINE_MERCHANT), 0);
    }
}
