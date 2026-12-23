//! One card, one Action and one Coffers. With Baker in the kingdom each player starts with one
//! Coffers (`setup.rs`; CornucopiaGuilds-2024 p.4).

use crate::card::prelude::*;

pub(crate) struct Baker;

impl Behavior for Baker {
    const ID: CardId = id::BAKER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Baker>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coffers(me.owner(), 1);
}

frames!(Baker => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Baker", "Smithy", "Chapel", "Militia", "Village", "Throne Room"];
    const SPEND: Choice = Choice::SPEND_COFFERS;

    fn held(hand: &[CardId], coffers: u16, villagers: u16) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::GOLD; 6], &[], &[]);
        g.set_tokens(P0, coffers, villagers, 0);
        g.action_phase();
        g
    }

    /// CornucopiaGuilds-2024 p.4: one Coffers each at setup, only with Baker in the game.
    #[test]
    fn with_baker_in_the_game_each_player_starts_with_one_coffers() {
        for (piles, n) in [(&PILES[..], 1), (&PILES[1..], 0)] {
            let g = Game::new(piles);
            assert_eq!([g.tokens(P0), g.tokens(P1)], [(n, 0, 0); 2], "{piles:?}");
        }
    }

    #[test]
    fn baker_draws_one_gives_an_action_and_a_coffers() {
        let mut g = held(&[id::BAKER], 0, 0);
        g.play(id::BAKER);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions(), g.tokens(P0).0), (1, 1, 1));
        let mut g = held(&[id::THRONE_ROOM, id::BAKER], 0, 0);
        g.play(id::THRONE_ROOM);
        g.play(id::BAKER);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions(), g.tokens(P0).0), (2, 2, 2));
    }

    /// Q-0181: at every decision of the player's own turn, a phase's, a card's and a set
    /// pick's, one coin each, and the decision is asked again.
    #[test]
    fn a_coffers_is_spent_at_any_decision_of_the_turn() {
        let mut g = held(&[id::CHAPEL, id::COPPER, id::ESTATE], 4, 0);
        let spend = |g: &mut Game, coins: u16| {
            let asks = g.asks();
            g.step(SPEND);
            assert_eq!((g.asks(), g.coins(), g.tokens(P0).0), (asks, coins, 4 - coins));
        };
        spend(&mut g, 1);
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        spend(&mut g, 2);
        g.step(card(id::ESTATE));
        g.until(P0, Phase::Buy);
        spend(&mut g, 3);
        g.step(card(id::SILVER));
        assert!(g.legal().contains(&SPEND), "after a purchase too, with no Buy left");
    }

    /// The other player never spends in this turn, whatever they hold.
    #[test]
    fn the_other_player_s_decision_offers_no_coffers() {
        let mut g = held(&[id::MILITIA], 1, 0);
        g.set_tokens(P1, 3, 0, 0);
        g.arrange(P1, &[id::COPPER, id::COPPER, id::COPPER, id::ESTATE], &[], &[], &[]);
        g.play(id::MILITIA);
        assert_eq!(g.asks().map(|a| a.0), Some(P1));
        assert!(!g.legal().contains(&SPEND));
        g.refused(SPEND);
    }

    /// With nothing else to do, the Buy decision is still returned while a Coffers is left.
    #[test]
    fn a_turn_with_coffers_left_does_not_end_by_itself() {
        let mut g = held(&[], 1, 0);
        g.until(P0, Phase::Buy);
        g.step(card(id::COPPER));
        assert_eq!((g.asks(), g.legal()), (Some((P0, Asker::Turn(Phase::Buy), 0)), vec![Choice::Stop, SPEND]));
        g.step(SPEND);
        assert_eq!(g.turn().0, P1, "with nothing left the turn ends");
    }

    /// Debt is paid with the coin a Coffers gives, and only then is a card offered.
    #[test]
    fn a_coffers_pays_debt() {
        let mut g = held(&[], 1, 0);
        g.set_debt(P0, 1);
        g.until(P0, Phase::Buy);
        assert!(g.legal() == vec![Choice::Stop, SPEND]);
        g.step(SPEND);
        g.step(Choice::PAY_DEBT);
        assert_eq!((g.coins(), g.debt(P0), g.tokens(P0).0), (0, 0, 0));
        assert!(g.legal().contains(&card(id::COPPER)));
    }

    /// Villagers: an Action each, also after the last Action is used, only at the Action
    /// phase's decision, which is returned while one is left.
    #[test]
    fn a_villager_is_an_action_in_the_action_phase() {
        let mut g = held(&[id::VILLAGE, id::SMITHY], 0, 2);
        g.set_actions(0);
        g.run_steps(&[]);
        assert_eq!(g.legal(), vec![Choice::Stop, Choice::SPEND_VILLAGER]);
        g.step(Choice::SPEND_VILLAGER);
        assert_eq!((g.actions(), g.tokens(P0).1), (1, 1));
        g.play(id::SMITHY);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
        g.until(P0, Phase::Buy);
        assert!(!g.legal().contains(&Choice::SPEND_VILLAGER));
        g.refused(Choice::SPEND_VILLAGER);
    }

    /// Possession: the possessed player's tokens are offered, the possessor answers, and what
    /// Baker gives stays with the possessed player (Q-0203).
    #[test]
    fn in_a_possessed_turn_the_possessed_player_s_tokens_are_used() {
        let mut g = possessed(&PILES, &[id::BAKER], &[id::COPPER; 6]);
        g.set_tokens(P0, 5, 5, 0);
        g.set_tokens(P1, 1, 1, 0);
        assert_eq!(g.actor(), Some(P0));
        g.step(SPEND);
        g.step(Choice::SPEND_VILLAGER);
        assert_eq!((g.coins(), g.actions(), g.tokens(P1), g.tokens(P0)), (1, 2, (0, 0, 0), (5, 5, 0)));
        assert!(!g.legal().contains(&SPEND) && !g.legal().contains(&Choice::SPEND_VILLAGER));
        g.play(id::BAKER);
        assert_eq!((g.tokens(P1).0, g.tokens(P0).0), (1, 5));
    }

    /// Band of Misfits' cost stops at 4; Overlord plays Baker without moving it.
    #[test]
    fn overlord_plays_baker() {
        for (by, mut g) in commanded(id::BAKER, &[], &[id::GOLD]) {
            assert_eq!(by, id::OVERLORD);
            assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.tokens(P0).0), (1, 2), "setup's one and Baker's");
            g.step(SPEND);
            assert_eq!(g.coins(), 1);
        }
    }
}
