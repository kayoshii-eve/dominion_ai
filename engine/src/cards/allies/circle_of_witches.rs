//! An Ally: after a player has resolved a play of a Liaison, three Favors give the other player a
//! Curse, once for each play. No Attack is played, so nothing answers one (Allies-2023 p.9).

use crate::card::prelude::*;

pub(crate) struct CircleOfWitches;

const FAVORS: u8 = 3;

impl Behavior for CircleOfWitches {
    const ID: CardId = id::CIRCLE_OF_WITCHES;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::ActionResolved, live: Live::Table, optional: true, fire }];
    const WANTS: Option<WantsFn> = Some(wants);
}

/// A Liaison in play or not, one that a card played where it lies too (Q-0215).
fn wants(s: &State, f: &Fired) -> bool {
    let liaison = |p: PlayId| s.types_of(p.card()).has(Types::LIAISON);
    f.play.is_some_and(liaison) && s.favors(f.player) >= FAVORS.into()
}

/// The Favors are paid also when no Curse is left.
fn fire(h: Hook<'_, CircleOfWitches>, f: Fired) {
    let curse = h.state().slot_of(id::CURSE).expect("every game has the Curses");
    let mut p = h.plan();
    p.spend_favors(f.player, FAVORS);
    p.gain(f.player.other(), curse, GainTo::Discard);
}

frames!(CircleOfWitches => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const CIRCLE: Choice = Choice::Card(id::CIRCLE_OF_WITCHES);

    fn curses(g: &Game, p: Player) -> u8 {
        g.count(Loc::Discard(p), id::CURSE)
    }

    fn ready(favors: u16, hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Underling", "Moat", "Village", "Throne Room"]);
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.set_favors(P0, favors);
        g
    }

    fn offered(g: &Game) -> bool {
        g.asks().is_some_and(|a| a.0 == P0 && a.2 == 1) && g.legal().contains(&CIRCLE)
    }

    /// The Favor of the Liaison itself counts, and an Action that is no Liaison offers nothing.
    #[test]
    fn three_favors_after_a_liaison_give_the_other_player_a_curse() {
        for (favors, asked) in [(1, false), (2, true), (6, true)] {
            let mut g = ready(favors, &[id::VILLAGE, id::UNDERLING]);
            g.play(id::VILLAGE);
            assert!(!offered(&g), "a Village");
            g.play(id::UNDERLING);
            assert_eq!(offered(&g), asked, "{favors}");
            if asked {
                g.accepted(&[CIRCLE, Choice::Stop]);
                g.step(CIRCLE);
                assert_eq!((curses(&g, P0), curses(&g, P1), g.favors()), (0, 1, [favors - 2, 1]));
                assert!(!offered(&g), "once for a play");
            }
        }
    }

    /// No Attack: a Moat in hand answers nothing. With no Curse left the Favors are gone all the same.
    #[test]
    fn nothing_answers_it_and_an_empty_pile_is_paid_for() {
        let mut g = ready(2, &[id::UNDERLING]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER; 6], &[], &[]);
        g.play(id::UNDERLING);
        g.step(CIRCLE);
        assert_eq!((curses(&g, P1), g.asks().map(|a| a.0)), (1, Some(P0)));

        let mut g = ready(2, &[id::UNDERLING]);
        let left = g.count(Loc::Supply, id::CURSE);
        g.drain(id::CURSE, left);
        g.play(id::UNDERLING);
        g.step(CIRCLE);
        assert_eq!((curses(&g, P1), g.favors()), (0, [0, 1]));
    }

    /// Each play of the Liaison is one use: by Throne Room, by Royal Carriage, and of a card played
    /// where it lies, whose host's own play is no Liaison's.
    #[test]
    fn each_play_of_a_liaison_is_one_use() {
        for &host in Host::of(id::UNDERLING) {
            let mut g = hosted_after(&[], host, id::UNDERLING, &[], &[], |g| g.set_favors(P0, 20));
            let mut uses = 0;
            // Royal Carriage is called with the first use taken; the replay offers another.
            while g.asks().is_some_and(|a| a.2 == 1) {
                let legal = g.legal();
                if legal.contains(&CIRCLE) {
                    g.step(CIRCLE);
                    uses += 1;
                } else {
                    let carriage = card(id::ROYAL_CARRIAGE);
                    g.step(if legal.contains(&carriage) { carriage } else { Choice::Stop });
                }
            }
            assert_eq!((uses, u16::from(curses(&g, P1))), (host.plays(), host.plays()), "{host:?}");
        }
    }

    /// Under Reckless the instructions are followed twice in one play: two Favors and one use.
    #[test]
    fn reckless_gives_two_favors_and_one_use() {
        let mut g = Game::traits(&["Underling", "Village"], &[], &[("Reckless", "Underling")]);
        g.arrange(P0, &[id::UNDERLING], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.set_favors(P0, 4);
        g.play(id::UNDERLING);
        assert_eq!((g.favors(), offered(&g)), ([6, 1], true));
        g.step(CIRCLE);
        assert_eq!((g.favors(), curses(&g, P1), offered(&g)), ([3, 1], 1, false));
    }

    /// The Ally's use after a replay asks about no Reserve card: the window of the play itself, which
    /// opens again, does, once.
    #[test]
    fn a_replay_asks_about_the_mat_once() {
        let mut g = Game::new(&["Underling", "Royal Carriage"]);
        g.arrange(P0, &[id::UNDERLING], &[id::COPPER; 8], &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.set_favors(P0, 1);
        g.action_phase();
        g.play(id::UNDERLING);
        g.accepted(&[card(id::ROYAL_CARRIAGE), Choice::Stop]);
        g.refused(CIRCLE);
        g.step(card(id::ROYAL_CARRIAGE));
        g.accepted(&[CIRCLE, Choice::Stop]);
        g.refused(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        // The use of the first play is still there, with the Favor the replay gave.
        g.accepted(&[CIRCLE, card(id::ROYAL_CARRIAGE), Choice::Stop]);
        g.step(Choice::Stop);
        assert_eq!((g.asks().map(|a| a.2), g.favors()), (Some(0), [3, 1]));
    }

    /// The Ally opens a window after a Treasure's play too, and no Reserve card that waits for an
    /// Action can be called in it.
    #[test]
    fn a_treasure_lets_nobody_call_a_card_from_the_mat() {
        let mut g = Game::new(&["Underling", "Coin of the Realm", "Royal Carriage"]);
        g.arrange(P0, &[id::SILVER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.to_mat(P0, id::COIN_OF_THE_REALM);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.set_favors(P0, 5);
        g.until(P0, Phase::Treasure);
        g.step(card(id::SILVER));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
    }

    /// The set-aside card of Way of the Mouse is a Liaison played, whatever card used the Way.
    #[test]
    fn the_card_of_the_mouse_is_a_play_of_a_liaison() {
        let mut g = Game::mouse(&["Village"], "Underling", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.set_favors(P0, 2);
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert!(offered(&g));
        g.step(CIRCLE);
        assert_eq!((curses(&g, P1), g.favors()), (1, [0, 1]));
    }

    /// In a possessed turn the possessor decides, the possessed player pays, and the possessor gains
    /// the Curse.
    #[test]
    fn in_a_possessed_turn_the_possessor_can_curse_only_themselves() {
        let mut g = possessed(&["Underling"], &[id::UNDERLING], &[id::COPPER; 8]);
        g.set_favors(P1, 2);
        g.play(id::UNDERLING);
        assert_eq!((g.actor(), g.legal().contains(&CIRCLE)), (Some(P0), true));
        g.step(CIRCLE);
        assert_eq!((curses(&g, P0), curses(&g, P1), g.favors()), (1, 0, [1, 0]));
    }
}
