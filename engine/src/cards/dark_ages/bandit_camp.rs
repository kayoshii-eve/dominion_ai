//! A card, two Actions, and a Spoils from the pile beside the Supply (Dominion-Rules-DarkAges p.5).

use crate::card::prelude::*;

pub(crate) struct BanditCamp;

impl Behavior for BanditCamp {
    const ID: CardId = id::BANDIT_CAMP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = super::spoils::BRINGS;
}

fn play(h: Hook<'_, BanditCamp>, me: Me) {
    let spoils = super::spoils::pile(h.state());
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.gain(me.owner(), spoils, GainTo::Discard);
}

frames!(BanditCamp => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Bandit Camp", "Throne Room", "Royal Carriage", "Overlord", "Workshop"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::GOLD, id::SILVER, id::COPPER], &[], &[]);
        g.action_phase();
        g
    }

    /// The Spoils in the pile and in P0's discard pile.
    fn spoils(g: &Game) -> (u8, u8) {
        (g.count(Loc::Supply, id::SPOILS), g.count(Loc::Discard(P0), id::SPOILS))
    }

    /// Dominion-Rules-DarkAges p.5: a card, two Actions, a Spoils that both players see.
    #[test]
    fn it_draws_and_gains_a_spoils() {
        let mut g = ready(&[id::BANDIT_CAMP]);
        assert_eq!(spoils(&g), (15, 0));
        g.play(id::BANDIT_CAMP);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0)), g.actions()), (1, 1, 2));
        assert_eq!((spoils(&g), g.top_of_discard(P0)), ((14, 1), Some(id::SPOILS)));
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::SPOILS), 1);
    }

    /// Each play gains one: twice under Throne Room and a Royal Carriage, once by Overlord.
    #[test]
    fn each_play_gains_one() {
        let mut g = ready(&[id::THRONE_ROOM, id::BANDIT_CAMP]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::BANDIT_CAMP));
        assert_eq!((spoils(&g), g.size(Loc::Hand(P0)), g.actions()), ((13, 2), 2, 4));

        let mut g = ready(&[id::BANDIT_CAMP]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::BANDIT_CAMP);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(spoils(&g), (13, 2));

        let mut g = ready(&[id::OVERLORD]);
        let left = g.count(Loc::Supply, id::BANDIT_CAMP);
        g.play(id::OVERLORD);
        g.step(card(id::BANDIT_CAMP));
        assert_eq!((spoils(&g), g.count(Loc::Supply, id::BANDIT_CAMP)), ((14, 1), left));
    }

    /// The same page: with the pile empty the rest happens, and the pile is no empty Supply pile.
    #[test]
    fn with_no_spoils_left_it_draws_all_the_same() {
        let mut g = ready(&[id::BANDIT_CAMP]);
        g.drain(id::SPOILS, 15);
        assert_eq!(g.s.empty_supply_piles(), 0);
        g.play(id::BANDIT_CAMP);
        assert_eq!((spoils(&g), g.size(Loc::Hand(P0)), g.actions()), ((0, 0), 1, 2));
    }

    /// In a possessed turn the possessor gains the Spoils.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_the_spoils() {
        let mut g = possessed(&PILES, &[id::BANDIT_CAMP], &[id::COPPER; 6]);
        g.play(id::BANDIT_CAMP);
        assert_eq!((g.count(Loc::Discard(P0), id::SPOILS), g.count(Loc::Discard(P1), id::SPOILS)), (1, 0));
        assert_eq!(g.size(Loc::Hand(P1)), 1);
    }

    #[test]
    fn the_draw_is_hidden() {
        alike(P1, drawing(&PILES, id::BANDIT_CAMP, 1), 1, playing(&[id::BANDIT_CAMP]));
    }
    /// Plunder p.4: with Reckless on its pile its instructions are followed twice, so it gains two.
    #[test]
    fn a_reckless_one_gains_two() {
        let mut g = Game::traits(&PILES, &["Reckless"], &[("Reckless", "Bandit Camp")]);
        g.arrange(P0, &[id::BANDIT_CAMP], &[id::GOLD, id::SILVER, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::BANDIT_CAMP);
        assert_eq!((spoils(&g), g.size(Loc::Hand(P0)), g.actions()), ((13, 2), 2, 4));
    }
}
