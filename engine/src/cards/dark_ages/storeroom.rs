//! A Buy; cards are discarded and as many drawn; then cards are discarded for a coin each
//! (Dominion-Rules-DarkAges p.10). Each discard goes at once and shows its number and one card
//! (Q-0009).

use crate::card::prelude::*;

pub(crate) struct Storeroom;

impl Behavior for Storeroom {
    const ID: CardId = id::STOREROOM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Storeroom>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.pick(ForCards { owner: me.owner() });
}

fn any_of_hand(s: &State, owner: Player) -> SetSpec {
    let held = s.size(Loc::Hand(owner)).min(u8::MAX as u16) as u8;
    SetSpec { from: Loc::Hand(owner), min: 0, max: held }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ForCards {
    owner: Player,
}

impl Selects<Storeroom> for ForCards {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        any_of_hand(s, self.owner)
    }

    fn take(self, h: Hook<'_, Storeroom>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.draw(self.owner, n);
        p.pick(ForCoins { owner: self.owner });
        spent
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ForCoins {
    owner: Player,
}

impl Selects<Storeroom> for ForCoins {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        any_of_hand(s, self.owner)
    }

    fn take(self, h: Hook<'_, Storeroom>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.add_coins(n);
        spent
    }
}

frames!(Storeroom => enum Frame {
    pick ForCards(ForCards),
    pick ForCoins(ForCoins),
});
holds!(ForCards { owner });
holds!(ForCoins { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn discards_for_cards_then_for_coins_through_every_host() {
        for &host in Host::of(id::STOREROOM) {
            let mut g = hosted(host, id::STOREROOM, &[id::ESTATE, id::ESTATE, id::ESTATE], &[id::DUCHY, id::CURSE]);
            for play in 0..host.plays() {
                if play == 1 {
                    host.again(&mut g);
                }
                let drawn = [id::DUCHY, id::CURSE][play as usize];
                g.step(card(id::ESTATE));
                g.step(Choice::Stop);
                assert_eq!(g.count(Loc::Hand(P0), drawn), 1, "{host:?}");
                // The card just drawn may go: it is the last kind in hand, so the pick ends itself.
                g.step(card(drawn));
            }
            assert_eq!(g.coins(), host.plays(), "{host:?}");
            assert_eq!(u16::from(g.buys()), 1 + host.plays());
        }
    }

    /// Two discarded draw two, and two more discarded give two coins.
    #[test]
    fn as_many_as_were_discarded() {
        let mut g = Game::new(&["Storeroom"]);
        let hand = [id::STOREROOM, id::ESTATE, id::ESTATE, id::CURSE];
        g.arrange(P0, &hand, &[id::DUCHY, id::DUCHY, id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::STOREROOM);
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!((g.count(Loc::Hand(P0), id::DUCHY), g.size(Loc::Deck(P0))), (2, 1));
        g.step(card(id::DUCHY));
        g.step(card(id::DUCHY));
        g.step(Choice::Stop);
        assert_eq!(g.coins(), 2);
    }

    /// Both discards may be empty, and an empty hand asks nothing that can be answered.
    #[test]
    fn may_discard_nothing() {
        let mut g = Game::new(&["Storeroom"]);
        g.arrange(P0, &[id::STOREROOM, id::ESTATE], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::STOREROOM);
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.coins(), g.size(Loc::Discard(P0))), (1, 0, 0));
        let mut g = Game::new(&["Storeroom"]);
        g.arrange(P0, &[id::STOREROOM], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::STOREROOM);
        assert!(g.past_actions() && g.buys() == 2);
    }

    /// Q-0009: the two cards discarded show their number and one on top, and the cards drawn are
    /// P0's alone.
    #[test]
    fn a_discard_shows_one_card_and_the_draws_stay_hidden() {
        let mut g = Game::new(&["Storeroom"]);
        g.arrange(P0, &[id::STOREROOM, id::ESTATE, id::CURSE], &[id::GOLD, id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::STOREROOM);
        g.step(card(id::ESTATE));
        g.step(card(id::CURSE));
        assert_eq!(g.known(P1, Loc::Discard(P0)), 1);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::GOLD), 0);
        let w = worlds(&["Storeroom"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::STOREROOM, id::ESTATE, x], &[id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::STOREROOM, id::ESTATE]));
    }

    #[test]
    fn a_coin_for_each_of_four_discarded() {
        let mut g = Game::new(&["Storeroom"]);
        let hand = [id::STOREROOM, id::ESTATE, id::ESTATE, id::DUCHY, id::CURSE, id::GOLD];
        g.arrange(P0, &hand, &[], &[], &[]);
        g.action_phase();
        g.play(id::STOREROOM);
        g.step(Choice::Stop);
        for c in [id::ESTATE, id::ESTATE, id::DUCHY, id::CURSE] {
            g.step(card(c));
        }
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (4, 1));
    }
}
