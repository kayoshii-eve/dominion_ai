//! An Event: up to five cards of the discard pile stay, the others are shuffled into the deck; then a
//! Duchy (`docs/rules/cards/empires.md`, Annex).

use crate::card::prelude::*;

pub(crate) struct Annex;

impl Behavior for Annex {
    const ID: CardId = id::ANNEX;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Annex>, buyer: Player) {
    let duchy = h.state().slot_of(id::DUCHY);
    let mut p = h.plan();
    p.look_discard(buyer);
    p.pick(Stay { buyer });
    if let Some(duchy) = duchy {
        p.gain(buyer, duchy, GainTo::Discard);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Stay {
    buyer: Player,
}

impl Selects<Annex> for Stay {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Discard(self.buyer), min: 0, max: 5 }
    }

    fn take(self, h: Hook<'_, Annex>, sel: Selection) -> Spent {
        h.plan().shuffle_unselected(sel)
    }
}

frames!(Annex => enum Frame {
    pick Stay(Stay),
});
holds!(Stay { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const ANNEX: Choice = Choice::Card(id::ANNEX);
    const STAY: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::ANNEX), 0));

    /// P0's Buy decision over `top` and two Coppers, with `discard`, whose cards both players saw go
    /// there.
    fn ready(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(&["Village", "Gardens"], &["Annex"], &[]);
        g.arrange(P0, &[], top, &[id::COPPER; 2], discard);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.ask_everything();
        g
    }

    /// How many of each of `cards` `at` holds.
    fn held(g: &Game, at: Loc, cards: &[CardId]) -> Vec<u8> {
        cards.iter().map(|&c| g.count(at, c)).collect()
    }

    /// Dominion-Empires-Rules p.11: those that stay lie in the discard pile, with the Duchy, and every
    /// other card is in the deck, where nobody knows its place.
    #[test]
    fn up_to_five_stay_and_the_rest_is_shuffled_in() {
        let discard = [id::GOLD, id::GOLD, id::ESTATE, id::ESTATE, id::CURSE, id::SILVER, id::VILLAGE];
        for n in 0..=5 {
            let mut g = ready(&[id::GARDENS], &discard);
            g.step(ANNEX);
            assert_eq!((g.asks(), g.debt(P0)), (STAY, 8));
            let stays = [id::SILVER, id::ESTATE, id::ESTATE, id::CURSE, id::VILLAGE];
            for _ in 0..n {
                let next = g.legal().into_iter().find(|c| stays.iter().any(|&s| card(s) == *c));
                g.step(next.expect("one of those left"));
            }
            g.close(id::ANNEX);
            assert_eq!((g.count(Loc::Discard(P0), id::DUCHY), g.size(Loc::Discard(P0))), (1, n + 1));
            assert_eq!(g.size(Loc::Deck(P0)), 3 + 7 - n);
            assert_eq!(held(&g, Loc::Deck(P0), &[id::GOLD, id::GARDENS]), [2, 1]);
            assert_eq!([P0, P1].map(|p| g.known(p, Loc::Deck(P0))), [0, 0], "{n}: every place is new");
        }
    }

    /// The deck is shuffled also when every card stays, or there is none. Without a Duchy left nothing is
    /// gained, and the rest is as it was.
    #[test]
    fn with_none_to_shuffle_in_the_deck_is_shuffled_all_the_same() {
        for discard in [&[][..], &[id::ESTATE]] {
            for left in [true, false] {
                let mut g = ready(&[id::GARDENS], discard);
                if !left {
                    g.drain(id::DUCHY, g.count(Loc::Supply, id::DUCHY));
                }
                assert_eq!(g.known(P0, Loc::Deck(P0)), 1);
                g.step(ANNEX);
                if !discard.is_empty() {
                    g.step(card(id::ESTATE));
                }
                g.close(id::ANNEX);
                assert_eq!((g.known(P0, Loc::Deck(P0)), g.size(Loc::Deck(P0))), (0, 3));
                assert_eq!(g.size(Loc::Discard(P0)), discard.len() as u16 + u16::from(left));
            }
        }
    }

    /// What the other player knew of the pile, as far as it must still lie there: of three Golds two went
    /// at most, when two cards went.
    #[test]
    fn the_other_player_knows_of_the_pile_what_must_have_stayed() {
        let mut g = ready(&[], &[id::GOLD, id::GOLD, id::GOLD, id::ESTATE, id::CURSE]);
        g.step(ANNEX);
        for c in [id::GOLD, id::GOLD, id::GOLD] {
            g.step(card(c));
        }
        g.close(id::ANNEX);
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::GOLD), 2, "two of three, and the pile's top shows no Gold gone");
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::DUCHY), 1);
    }

    /// Two worlds that differ in which card stays and which goes: the other player tells them apart by
    /// nothing before a card is shown.
    #[test]
    fn the_other_player_sees_only_how_many_stay() {
        let build = |g: &mut Game, x, y| {
            g.arrange(P0, &[], &[id::COPPER; 6], &[], &[x, y, id::COPPER, id::COPPER]);
            g.hide_discard(P0);
        };
        let [mut a, mut b] = {
            let mut two = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
                let mut g = Game::traits(&["Village"], &["Annex"], &[]);
                build(&mut g, x, y);
                g.action_phase();
                g.until(P0, Phase::Buy);
                g.ask_everything();
                g
            });
            two.iter_mut().for_each(|g| g.step(ANNEX));
            two
        };
        // The top of the pile, which is in sight, stays there.
        for (g, c) in [(&mut a, id::GOLD), (&mut b, id::SILVER)] {
            g.step(card(id::COPPER));
            g.step(card(c));
        }
        for g in [&mut a, &mut b] {
            g.close(id::ANNEX);
        }
        let seen = |g: &Game| g.s.observe(P1);
        assert_eq!(seen(&a), seen(&b));
        assert_ne!(a.s.observe(P0), b.s.observe(P0));
    }

    /// In a possessed turn the possessor looks and picks, takes the Debt and gains the Duchy.
    #[test]
    fn in_a_possessed_turn_the_possessor_picks_and_gains() {
        let mut g = Game::traits(&["Possession", "Village"], &["Annex"], &[]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &[id::COPPER; 5], &[], &[id::GOLD, id::ESTATE]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P1, Phase::Buy);
        g.ask_everything();
        g.step(ANNEX);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::ANNEX), 0)), Some(P0)));
        g.step(card(id::GOLD));
        g.close(id::ANNEX);
        assert_eq!((g.debt(P0), g.debt(P1), g.count(Loc::Discard(P0), id::DUCHY)), (8, 0, 1));
        assert_eq!((g.count(Loc::Discard(P1), id::GOLD), g.size(Loc::Discard(P1))), (1, 1));
    }

    /// Bought twice, with a Buy for each, once the Debt of the first is paid.
    #[test]
    fn it_can_be_bought_again_when_its_debt_is_paid() {
        let mut g = ready(&[], &[id::ESTATE]);
        g.set_buys(2);
        g.add_coins(8);
        g.step(ANNEX);
        g.close(id::ANNEX);
        assert!(!g.legal().contains(&ANNEX));
        for _ in 0..8 {
            g.step(Choice::PAY_DEBT);
        }
        g.step(ANNEX);
        g.close(id::ANNEX);
        assert_eq!((g.debt(P0), g.count(Loc::Discard(P0), id::DUCHY), g.count(Loc::Deck(P0), id::DUCHY)), (8, 1, 1));
    }
}
