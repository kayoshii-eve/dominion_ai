//! One card and one more Action now; until the turn ends, the player's first Silver play
//! brings one extra coin. Several Merchants each add a coin to that same first Silver;
//! a later Silver brings nothing (Dominion2nd p.13).

use crate::card::prelude::*;

pub(crate) struct Merchant;

impl Behavior for Merchant {
    const ID: CardId = id::MERCHANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Merchant>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.this_turn(me.owner(), When::Played, FirstSilver);
}

/// Two Merchants register the same value: one pending entry with a count of two, so the first
/// Silver brings two coins. `f.player` is the Merchant's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FirstSilver;

impl Later<Merchant> for FirstSilver {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.play.is_some_and(|play| {
            play.owner() == f.player && s.id(play.card()) == id::SILVER && s.played_this_turn(play.card()) == 1
        })
    }

    fn resume(self, h: Hook<'_, Merchant>, _f: Fired) {
        h.plan().add_coins(1);
    }
}

frames!(Merchant => enum Frame {
    later FirstSilver(FirstSilver),
});
holds!(FirstSilver {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn merchants_played(n: usize, rules: Rules) -> Game {
        let mut g = Game::with(&["Merchant"], rules, 17);
        let mut hand = vec![id::MERCHANT; n];
        hand.extend([id::SILVER, id::SILVER]);
        g.arrange(P0, &hand, &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        for _ in 0..n {
            g.play(id::MERCHANT);
        }
        g.until(P0, Phase::Treasure);
        g
    }

    /// Dominion2nd p.13: one card and one more Action when played; the first Silver played
    /// this turn brings one coin more; a second Silver does not.
    #[test]
    fn merchant_adds_a_coin_to_the_first_silver_only() {
        let mut g = merchants_played(1, Rules::default());
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::COPPER)), (1, 1));
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 3);
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 5);
    }

    /// Dominion2nd p.13: two Merchants each add a coin to the first Silver, and nothing to the
    /// second.
    #[test]
    fn two_merchants_add_two_coins_to_the_first_silver() {
        let mut g = merchants_played(2, Rules::default());
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 4);
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 6);
    }

    /// The coin is required, not offered with Stop: with `auto_single` off the Silver's window
    /// is returned with Merchant's effect as its one choice. "Play all" stops there and goes on.
    #[test]
    fn merchants_coin_is_a_required_effect_of_the_silvers_window() {
        let mut g = merchants_played(1, Rules { auto_single: false });
        g.step(Choice::Mode(0));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 1)));
        assert_eq!(g.legal(), [card(id::MERCHANT)]);
        g.refused(Choice::Stop);
        g.step(card(id::MERCHANT));
        assert_eq!(g.coins(), 2 + 1 + 2 + 1, "Silver, Merchant, Silver, Copper");
    }

    /// No Silver this turn: nothing; the effect ends with the turn, so a Silver next turn
    /// brings two coins.
    #[test]
    fn merchants_effect_ends_with_the_turn() {
        let mut g = Game::new(&["Merchant"]);
        g.arrange(P0, &[id::MERCHANT], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::MERCHANT);
        g.until(P0, Phase::Treasure);
        g.step(card(id::COPPER));
        assert_eq!(g.coins(), 1);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!(g.pending(), 0, "gone once the turn is over");
    }

    /// Dominion2nd p.8, p.13: the card Merchant draws is seen by P0 alone. The worlds swap a
    /// card in P0's hand with the one on top of its deck; P1 cannot tell them apart through
    /// P1's next decision.
    #[test]
    fn the_card_merchant_draws_is_hidden_from_the_other_player() {
        alike(P1, drawing(&["Merchant"], id::MERCHANT, 1), 1, playing(&[id::MERCHANT]));
    }
}
