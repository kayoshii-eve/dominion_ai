//! Four coins, then the hand is shown and each Treasure in it takes one away, never under 0
//! (Dominion-Rules-DarkAges p.8).

use crate::card::prelude::*;

pub(crate) struct PoorHouse;

impl Behavior for PoorHouse {
    const ID: CardId = id::POOR_HOUSE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, PoorHouse>, me: Me) {
    let mut p = h.plan();
    p.add_coins(4);
    p.reveal_hand(me.owner());
    p.then(Treasures { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Treasures {
    owner: Player,
}

impl Then<PoorHouse> for Treasures {
    fn resume(self, h: Hook<'_, PoorHouse>) {
        let (s, hand) = (h.state(), Loc::Hand(self.owner));
        let mut n = 0u8;
        s.each_kind(hand, &mut |k| {
            if s.types_of(k).has(Types::TREASURE) {
                n = n.saturating_add(s.count(hand, k));
            }
        });
        h.plan().lose_coins(n);
    }
}

frames!(PoorHouse => enum Frame {
    then Treasures(Treasures),
});
holds!(Treasures { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Each play adds 4 and takes 1 for each Treasure.
    #[test]
    fn four_less_the_treasures_in_hand_through_every_host() {
        for &host in Host::of(id::POOR_HOUSE) {
            let mut g = hosted(host, id::POOR_HOUSE, &[id::COPPER, id::SILVER, id::ESTATE], &[]);
            host.again(&mut g);
            assert_eq!(g.coins(), 2 * host.plays(), "{host:?}");
            assert_eq!(g.known(P1, Loc::Hand(P0)), g.size(Loc::Hand(P0)), "the hand was shown");
        }
    }

    /// More Treasures than 4 stop at 0, and coins from before are taken too.
    #[test]
    fn never_under_zero() {
        for (before, left) in [(false, 0), (true, 0)] {
            let mut g = Game::new(&["Poor House", "Festival"]);
            let mut hand = vec![id::FESTIVAL, id::POOR_HOUSE];
            hand.extend([id::COPPER; 7]);
            g.arrange(P0, &hand, &[], &[], &[]);
            g.action_phase();
            if before {
                g.play(id::FESTIVAL);
            }
            g.play(id::POOR_HOUSE);
            assert_eq!(g.coins(), left);
        }
        let mut g = Game::new(&["Poor House"]);
        g.arrange(P0, &[id::POOR_HOUSE], &[], &[], &[]);
        g.action_phase();
        g.play(id::POOR_HOUSE);
        assert_eq!(g.coins(), 4);
    }

    /// Four coins with the hand shown, two Debt and four Treasures in hand (Q-0021): Debt is paid
    /// before the coins go, one at a time, until none is left or the player goes on.
    #[test]
    fn debt_is_paid_before_the_coins_go() {
        let ready = || {
            let mut g = Game::new(&["Poor House"]);
            g.arrange(P0, &[id::POOR_HOUSE, id::COPPER, id::COPPER, id::SILVER, id::GOLD], &[], &[], &[]);
            g.action_phase();
            g.set_debt(P0, 2);
            g.set_debt(P1, 2);
            g.play(id::POOR_HOUSE);
            g
        };
        for paid in 0..=2 {
            let mut g = ready();
            assert_eq!(g.known(P1, Loc::Hand(P0)), 4, "the hand was shown");
            for n in 0..paid {
                assert_eq!(
                    (g.asks(), g.coins(), g.debt(P0)),
                    (Some((P0, Asker::Card(id::POOR_HOUSE), 1)), 4 - n, 2 - u32::from(n))
                );
                assert_eq!(g.legal(), [Choice::Stop, Choice::PAY_DEBT]);
                g.step(Choice::PAY_DEBT);
            }
            if paid < 2 {
                g.close(id::POOR_HOUSE);
            }
            assert_eq!((g.asks().map(|a| a.1), g.coins()), (Some(Asker::Turn(Phase::Treasure)), 0), "{paid} paid");
            assert_eq!((g.debt(P0), g.debt(P1)), (2 - paid as u32, 2));
        }
    }

    /// The place to pay is asked only where a payment can matter: not without Debt, for the other
    /// player's Debt, or when no coin goes. A coin on Coffers is offered there beside the payment.
    #[test]
    fn nothing_is_asked_where_nothing_can_be_paid() {
        for (mine, other, treasure, asked) in
            [(0, 2, id::GOLD, false), (1, 0, id::ESTATE, false), (1, 0, id::GOLD, true)]
        {
            let mut g = Game::new(&["Poor House"]);
            g.ask_everything();
            g.arrange(P0, &[id::POOR_HOUSE, treasure], &[], &[], &[]);
            g.action_phase();
            g.set_debt(P0, mine);
            g.set_debt(P1, other);
            g.set_tokens(P0, 1, 1, 0);
            g.play(id::POOR_HOUSE);
            assert_eq!(
                g.asks().map(|a| a.1) == Some(Asker::Card(id::POOR_HOUSE)),
                asked,
                "{mine} {other} {treasure:?}"
            );
            if asked {
                assert_eq!(g.legal(), [Choice::Stop, Choice::SPEND_COFFERS, Choice::PAY_DEBT]);
            }
        }
    }

    /// Each play of a Throne Room asks, also when an Overlord plays the card, and in a possessed
    /// turn the possessor pays the possessed player's Debt.
    #[test]
    fn every_play_asks_and_the_possessor_answers() {
        for (first, paid) in [(id::THRONE_ROOM, &[2, 1][..]), (id::OVERLORD, &[2])] {
            let mut g = Game::new(&["Poor House", "Throne Room", "Overlord"]);
            g.arrange(P0, &[&[first, id::POOR_HOUSE][..], &[id::COPPER; 5]].concat(), &[], &[], &[]);
            g.action_phase();
            g.set_debt(P0, 4);
            g.play(first);
            g.step(card(id::POOR_HOUSE));
            for &n in paid {
                for _ in 0..n {
                    assert_eq!(g.asks(), Some((P0, Asker::Card(id::POOR_HOUSE), 1)), "{first:?}");
                    g.step(Choice::PAY_DEBT);
                }
                g.close(id::POOR_HOUSE);
            }
            assert_eq!((g.coins(), u32::from(g.debt(P0))), (0, 4 - paid.iter().sum::<u32>()), "{first:?}");
            assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::POOR_HOUSE)), "{first:?}");
        }
        let mut g = possessed(&["Poor House"], &[id::POOR_HOUSE, id::COPPER], &[id::COPPER; 8]);
        g.set_debt(P0, 1);
        g.set_debt(P1, 1);
        g.play(id::POOR_HOUSE);
        assert_eq!((g.actor(), g.asks()), (Some(P0), Some((P1, Asker::Card(id::POOR_HOUSE), 1))));
        g.step(Choice::PAY_DEBT);
        assert_eq!((g.debt(P0), g.debt(P1), g.coins()), (1, 0, 2));
    }

    /// Only the hand is shown: the worlds swap two deck cards nobody has seen.
    #[test]
    fn the_deck_stays_hidden() {
        let w = worlds(&["Poor House"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::POOR_HOUSE, id::COPPER], &[x, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::POOR_HOUSE]));
    }
}
