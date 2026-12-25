//! Gained, it goes to the hand with an Action, and a Buy phase ends for more of the Action phase
//! (`docs/rules/cards/empires.md`, Villa).

use crate::card::prelude::*;

pub(crate) struct Villa;

impl Behavior for Villa {
    const ID: CardId = id::VILLA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Villa>, _me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.add_buys(1);
    p.add_coins(1);
}

/// The Action and the return come wherever the card has gone meanwhile. An Action gained in the other
/// player's turn has no use there.
fn gained(h: Hook<'_, Villa>, f: Fired) {
    let mine = h.state().turn_player() == f.player;
    let mut p = h.plan();
    p.take_moved(TakeTo::Hand);
    if mine {
        p.add_actions(1);
    }
    p.return_to_action(f.player);
}

frames!(Villa => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step};

    const VILLA: Choice = Choice::Card(id::VILLA);
    const ACTION: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Action), 0));
    const TREASURE: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Treasure), 0));

    /// P0's Action decision, with `hand` over a deck of Coppers.
    fn ready(piles: &[&str], hand: &[CardId]) -> Game {
        ready_with(piles, &[], hand)
    }

    fn ready_with(piles: &[&str], landscapes: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::traits(&[&["Villa"], piles].concat(), landscapes, &[]);
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    fn gain(player: Player) -> Step {
        let card = Game::new(&["Villa"]).slot(id::VILLA);
        Step::Gain { player, card, to: GainTo::Discard, own: true, bought: false }
    }

    /// What one turn has: Actions, Buys, coins.
    fn has(g: &Game) -> (u8, u8, u16) {
        (g.actions(), g.buys(), g.coins())
    }

    #[test]
    fn played_it_gives_two_actions_a_buy_and_a_coin() {
        let mut g = ready(&[], &[id::VILLA]);
        g.play(id::VILLA);
        assert_eq!(has(&g), (2, 2, 1));
    }

    /// Dominion-Empires-Rules p.11: into the hand, one Action, and the Action phase again; what the
    /// turn had stays. The Buy phase that comes after is a new one, in which Treasures are played.
    /// However often, nothing more waits on the stack.
    #[test]
    fn bought_it_brings_the_action_phase_back_with_all_the_turn_had() {
        let mut g = ready(&[], &[id::GOLD, id::GOLD, id::COPPER]);
        g.set_actions(0);
        g.set_buys(3);
        g.until(P0, Phase::Treasure);
        g.play(id::GOLD);
        g.play(id::GOLD);
        g.step(Choice::Stop);
        g.step(VILLA);
        assert_eq!((g.asks(), has(&g)), (ACTION, (1, 2, 2)));
        assert_eq!((g.count(Loc::Hand(P0), id::VILLA), g.size(Loc::Discard(P0)), g.frames()), (1, 0, 1));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::VILLA), 1, "both saw it go there");
        g.step(Choice::Stop);
        assert_eq!(g.asks(), TREASURE);
        assert!(g.legal().contains(&Choice::Card(id::COPPER)), "a card bought before forbids no Treasure now");
        g.play(id::COPPER);
        g.add_coins(1);
        g.step(VILLA);
        assert_eq!((g.asks(), has(&g), g.frames()), (ACTION, (2, 1, 0), 1));
        g.play(id::VILLA);
        g.play(id::VILLA);
        assert_eq!((has(&g), g.turn().2), ((4, 3, 2), 1));
    }

    /// Q-0121, answer B: an Event bought forbids Treasures for the turn, a card does not.
    #[test]
    fn after_an_event_no_treasure_is_played_in_the_next_buy_phase() {
        for event in [false, true] {
            let mut g = ready_with(&[], &["Delve"], &[id::COPPER]);
            g.until(P0, Phase::Buy);
            g.set_buys(3);
            g.add_coins(9);
            g.step(Choice::Card(if event { id::DELVE } else { id::SILVER }));
            g.step(VILLA);
            assert_eq!(g.asks(), ACTION);
            g.step(Choice::Stop);
            assert_eq!(g.asks(), if event { Some((P0, Asker::Turn(Phase::Buy), 0)) } else { TREASURE });
            assert_eq!(g.count(Loc::Hand(P0), id::COPPER), 1);
        }
    }

    /// By an Anvil among the Treasures: the Treasures left are played in the next Buy phase, and
    /// under "play all" none of them before it.
    #[test]
    fn a_treasure_that_gains_it_ends_the_playing_of_treasures() {
        let mut g = ready(&["Anvil"], &[id::ANVIL, id::COPPER, id::SILVER]);
        g.until(P0, Phase::Treasure);
        g.play(id::ANVIL);
        g.step(card(id::COPPER));
        g.step(VILLA);
        assert_eq!((g.asks(), g.frames(), g.count(Loc::Hand(P0), id::SILVER)), (ACTION, 1, 1));
        g.step(Choice::Stop);
        assert!(g.legal().contains(&Choice::Card(id::SILVER)));

        let mut g = ready(&[], &[id::COPPER, id::SILVER]);
        g.until(P0, Phase::Treasure);
        g.playing_all_treasures();
        g.run_steps(&[gain(P0)]);
        assert_eq!((g.asks(), g.size(Loc::InPlay(P0)), g.coins()), (ACTION, 0, 0));
    }

    /// In the window of the start of the Buy phase: that phase is over before its first Treasure.
    #[test]
    fn gained_as_the_buy_phase_starts_it_leaves_no_treasure_decision() {
        let mut g = ready(&[], &[id::COPPER]);
        g.until(P0, Phase::Treasure);
        g.buy_phase_starting();
        g.run_steps(&[gain(P0)]);
        assert_eq!((g.asks(), g.frames()), (ACTION, 1));
    }

    /// Two Hagglers on a Gold: the first brings a Villa and the Action phase; the second still waits,
    /// and its Villa, gained in the Action phase, gives its Action and returns nowhere.
    #[test]
    fn what_still_waits_of_the_purchase_runs_in_the_action_phase() {
        let mut g = ready(&["Haggler"], &[id::HAGGLER, id::HAGGLER]);
        g.set_actions(2);
        g.play(id::HAGGLER);
        g.play(id::HAGGLER);
        g.until(P0, Phase::Buy);
        g.add_coins(6);
        g.step(card(id::GOLD));
        assert!(g.s.in_buy_phase_of(P0));
        g.step(VILLA);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::HAGGLER)));
        assert!(!g.s.in_buy_phase_of(P0), "the second Haggler asks in the Action phase");
        g.step(VILLA);
        assert_eq!((g.asks(), g.actions(), g.frames()), (ACTION, 2, 1));
        assert_eq!((g.count(Loc::Hand(P0), id::VILLA), g.count(Loc::Discard(P0), id::GOLD)), (2, 1));
    }

    /// Out of its player's Buy phase it comes to the hand, and the phase stays: in the Action phase
    /// with an Action, at Night too, in the other player's turn with none.
    #[test]
    fn out_of_its_players_buy_phase_it_returns_nowhere() {
        let mut g = ready(&["Workshop"], &[id::WORKSHOP]);
        g.play(id::WORKSHOP);
        g.step(VILLA);
        assert_eq!((g.asks(), has(&g), g.count(Loc::Hand(P0), id::VILLA)), (ACTION, (1, 1, 0), 1));

        let mut g = ready(&["Werewolf"], &[id::WEREWOLF, id::COPPER]);
        g.until(P0, Phase::Night);
        g.run_steps(&[gain(P0)]);
        assert_eq!((g.asks(), g.actions()), (Some((P0, Asker::Turn(Phase::Night), 0)), 2));

        for phase in [Phase::Action, Phase::Treasure, Phase::Buy] {
            let mut g = ready(&["Village"], &[id::VILLAGE, id::COPPER]);
            g.until(P0, phase);
            g.run_steps(&[gain(P1)]);
            assert_eq!((g.asks(), has(&g)), (Some((P0, Asker::Turn(phase), 0)), (1, 1, 0)), "{phase:?}");
            assert_eq!(g.count(Loc::Hand(P1), id::VILLA), 1);
        }
    }

    /// `docs/rules/cards/empires.md`, Villa: the possessor gains it, to their hand, and the phase of
    /// the possessed turn stays.
    #[test]
    fn in_a_possessed_turn_the_possessor_has_it_and_the_phase_stays() {
        let mut g = possessed(&["Villa"], &[id::GOLD, id::GOLD], &[id::COPPER; 5]);
        g.set_buys(2);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(VILLA);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Turn(Phase::Buy), 0)), Some(P0)));
        assert_eq!((has(&g), g.count(Loc::Hand(P0), id::VILLA), g.count(Loc::Hand(P1), id::VILLA)), ((1, 1, 2), 1, 0));
    }

    /// W11: a Watchtower that takes it first leaves it nothing to move; the Action and the return come
    /// all the same. After it, the Watchtower does not find it in the discard pile any more.
    #[test]
    fn a_watchtower_first_takes_the_card_and_not_the_return() {
        let mut g = ready(&["Watchtower"], &[id::WATCHTOWER]);
        g.until(P0, Phase::Buy);
        g.add_coins(4);
        g.step(VILLA);
        assert_eq!(offered(&g.legal()), vec![Some("Villa"), Some("Watchtower")]);
        let mut second = g;
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!((g.asks(), g.actions(), g.count(Loc::Trash, id::VILLA)), (ACTION, 2, 1));
        second.step(VILLA);
        assert_eq!((second.asks(), second.count(Loc::Hand(P0), id::VILLA)), (ACTION, 1));
    }

    /// Reckless follows what a play says twice, and what a gain does once.
    #[test]
    fn of_a_reckless_pile_its_gain_acts_once() {
        let mut g = Game::traits(&["Villa"], &[], &[("Reckless", "Villa")]);
        g.arrange(P0, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.add_coins(4);
        g.step(VILLA);
        assert_eq!((g.asks(), g.actions()), (ACTION, 2));
        g.play(id::VILLA);
        assert_eq!(has(&g), (5, 2, 2));
    }

    /// A return is no start of the turn: what the start gave does not come again.
    #[test]
    fn the_start_of_the_turn_does_not_come_again() {
        let mut g = ready_with(&[], &["Barracks"], &[]);
        g.own(P0, id::BARRACKS);
        g.until(P0, Phase::Buy);
        g.add_coins(4);
        g.step(VILLA);
        assert_eq!((g.asks(), g.actions()), (ACTION, 2));
    }
}
