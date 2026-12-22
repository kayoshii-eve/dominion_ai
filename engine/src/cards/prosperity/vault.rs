//! Two cards; discard any number for a coin each; then the other player may discard two cards
//! and, having discarded two, draws one (Prosperity-2022 p.6). With one card held, that card may
//! be discarded for nothing. Not an Attack.

use crate::card::prelude::*;

pub(crate) struct Vault;

impl Behavior for Vault {
    const ID: CardId = id::VAULT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Vault>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.draw(owner, 2);
    p.pick(DiscardForCoins { owner });
    p.ask(Offer { other: owner.other() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardForCoins {
    owner: Player,
}

impl Selects<Vault> for DiscardForCoins {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX.into()) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: held }
    }

    fn take(self, h: Hook<'_, Vault>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.add_coins(n);
        spent
    }
}

modes!(
    pub(crate) enum ForACard {
        Discard,
    }
);

/// Whether the other player discards at all: Stop declines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    other: Player,
}

impl Decide<Vault> for Offer {
    type Answer = Option<ForACard>;

    fn subject(&self) -> Player {
        self.other
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<ForACard>) -> bool {
        a.is_none() || s.size(Loc::Hand(self.other)) > 0
    }

    fn resume(self, h: Hook<'_, Vault>, a: Option<ForACard>) {
        if a.is_some() {
            h.plan().pick(DiscardTwo { other: self.other });
        }
    }
}

/// Two cards, or the one card held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    other: Player,
}

impl Selects<Vault> for DiscardTwo {
    fn subject(&self) -> Player {
        self.other
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.other)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.other), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Vault>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.draw(self.other, u8::from(n == 2));
        spent
    }
}

frames!(Vault => enum Frame {
    pick DiscardForCoins(DiscardForCoins),
    ask Offer(Offer),
    pick DiscardTwo(DiscardTwo),
});
holds!(DiscardForCoins { owner });
holds!(Offer { other });
holds!(DiscardTwo { other });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Vault", "Throne Room", "Royal Carriage", "Overlord", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.arrange(P1, theirs, &[id::GOLD; 4], &[], &[]);
        g.action_phase();
        g
    }

    /// Prosperity-2022 p.6: two cards, a coin for each discarded, the drawn ones included; then
    /// the other player discards two and draws one.
    #[test]
    fn discards_for_coins_then_the_other_player_may_discard_two() {
        let mut g = ready(&[id::VAULT, id::ESTATE], &[id::DUCHY, id::COPPER], &[id::ESTATE, id::DUCHY, id::COPPER]);
        g.play(id::VAULT);
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (2, 1));
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::VAULT), 1)));
        g.step(Choice::Mode(0));
        // The second card is the one choice left after the first, so the pick closes by itself.
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::GOLD)), (2, 1));
    }

    /// Declining keeps the hand; one card held may be discarded and nothing is drawn; an empty
    /// hand is not asked.
    #[test]
    fn declining_one_card_and_none() {
        let mut g = ready(&[id::VAULT], &[id::COPPER; 2], &[id::ESTATE, id::DUCHY]);
        g.play(id::VAULT);
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P1)), g.coins()), (2, 0));
        let mut g = ready(&[id::VAULT], &[id::COPPER; 2], &[id::ESTATE]);
        g.play(id::VAULT);
        g.step(Choice::Stop);
        g.step(Choice::Mode(0));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::ESTATE)), (0, 1));
        let mut g = ready(&[id::VAULT], &[id::COPPER; 2], &[]);
        g.play(id::VAULT);
        g.step(Choice::Stop);
        assert!(g.past_actions() || g.asks().map(|a| a.1) == Some(Asker::Turn(Phase::Action)));
    }

    /// The other player's draw shuffles the two just discarded back in.
    #[test]
    fn the_other_player_s_draw_may_shuffle() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::VAULT], &[id::COPPER; 2], &[], &[]);
        g.arrange(P1, &[id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.play(id::VAULT);
        g.step(Choice::Stop);
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::Hand(P1), id::ESTATE), g.size(Loc::Deck(P1))), (1, 1));
    }

    /// Each play draws, discards and offers again; Overlord plays it once; in a possessed turn
    /// the possessor makes their own offer's choice.
    #[test]
    fn under_the_cards_that_play_it_and_in_a_possessed_turn() {
        let mut g = ready(&[id::THRONE_ROOM, id::VAULT], &[id::COPPER; 5], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VAULT));
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Hand(P0)), 4);
        let mut g = ready(&[id::VAULT], &[id::COPPER; 5], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::VAULT);
        g.step(Choice::Stop);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Hand(P0)), 4);
        let mut g = ready(&[id::OVERLORD], &[id::COPPER; 5], &[]);
        g.play(id::OVERLORD);
        g.step(card(id::VAULT));
        assert_eq!(g.size(Loc::Hand(P0)), 2);

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::ESTATE, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::VAULT], &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::VAULT);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::SILVER));
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.actor(), g.asks().map(|a| a.0)), (1, Some(P0), Some(P0)));
    }

    /// Neither player is shown the cards the other keeps, whether the other discards or
    /// declines.
    #[test]
    fn the_cards_kept_stay_hidden() {
        // The card a world does not hold lies unseen in the same player's deck, so that the
        // Supply is the same in both.
        let worlds = |mine: [CardId; 2], theirs: [CardId; 2], discards: bool| {
            let mut g = Game::with(&PILES, crate::state::Rules { auto_single: false }, 17);
            let c = id::COPPER;
            g.arrange(P0, &[id::VAULT, id::ESTATE, mine[0]], &[c, c, mine[1]], &[], &[]);
            g.arrange(P1, &[id::DUCHY, id::DUCHY, theirs[0]], &[id::GOLD, id::GOLD, theirs[1]], &[], &[]);
            g.action_phase();
            g.play(id::VAULT);
            g.step(card(id::ESTATE));
            g.step(Choice::Stop);
            let by_other = g.s.observe(P1);
            if discards {
                g.step(Choice::Mode(0));
                g.step(card(id::DUCHY));
                g.step(card(id::DUCHY));
            } else {
                g.step(Choice::Stop);
            }
            (by_other, g.s.observe(P0))
        };
        let (one, two) = ([id::CURSE, id::PROVINCE], [id::PROVINCE, id::CURSE]);
        let (silver, gold) = ([id::SILVER, id::GOLD], [id::GOLD, id::SILVER]);
        for discards in [false, true] {
            let a = worlds(one, silver, discards);
            assert_eq!(a.0, worlds(two, silver, discards).0, "what the player keeps");
            assert_eq!(a.1, worlds(one, gold, discards).1, "what the other keeps");
        }
    }
}
