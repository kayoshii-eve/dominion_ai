//! The modes the players have chosen in the effects in progress, noted by the run loop.
//!
//! An effect is one run of one card's instructions: a play, a trigger that fired, an Event bought, a
//! Boon or Hex received. While it has a step of its card left, this keeps how often each mode was
//! chosen in it, by whom: what a player who answers the effect's next question remembers. No card
//! says anything about it. The cards picked for a set in progress are `Zones::selected`.
//!
//! An effect is found by its place on the stack, not by a mark on each frame: its steps lie together,
//! above the frame the effect started over (`floor`), and everything an effect started inside it
//! writes lies above them.

use crate::decision::{Asker, MAX_MODES};
use crate::frame::Frame;
use crate::ids::{CardId, Player};
use crate::state::{Inline, State};
use crate::turn::EngineFrame;

/// Modes a card's question can have (`modes!`): the others are the token moves.
pub const EFFECT_MODES: usize = MAX_MODES - 2;

/// Effects in progress whose modes are kept at once. An effect takes a place once a mode was chosen in
/// it and gives it back when no step of its card is left, so each further place needs a question
/// answered inside such an effect: random games of every accepted card held one at most. An effect
/// that finds no place is not noted. Its later questions show no earlier mode; the game is the same.
pub(crate) const ANSWERS_CAP: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Chosen {
    /// The stack's height under the effect's first step.
    floor: u16,
    card: CardId,
    by: Player,
    times: [u8; EFFECT_MODES],
}

impl Default for Chosen {
    fn default() -> Chosen {
        Chosen { floor: 0, card: CardId(0), by: Player::P0, times: [0; EFFECT_MODES] }
    }
}

/// Innermost last.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Answers(Inline<Chosen, ANSWERS_CAP>);

/// Whether `f` can be a step of an effect of `card`. A step of the engine names no card, so it can.
/// Between two effects of one card that are in progress at once lies a frame that cannot: the play,
/// the window or the decision that the inner one started over.
fn belongs(f: &Frame, card: CardId) -> bool {
    match f {
        Frame::Card(c) => c.card_id() == card,
        Frame::Engine(EngineFrame::MayAct(m)) => m.card == card,
        Frame::Engine(f) => matches!(f, EngineFrame::Step(_) | EngineFrame::Looked { .. }),
    }
}

/// The height the effect of `card` started at, whose step lay right on top of `below`.
fn floor(below: &[Frame], card: CardId) -> u16 {
    below.iter().rposition(|f| !belongs(f, card)).map_or(0, |i| i + 1) as u16
}

impl Answers {
    /// `by` chose `mode` in a question of `card` that lay right on top of `below`.
    pub(in crate::kernel) fn note(&mut self, below: &[Frame], card: CardId, by: Player, mode: u8) {
        let floor = floor(below, card);
        let found = self.0.as_slice().iter().position(|a| (a.floor, a.card, a.by) == (floor, card, by));
        if found.is_none() && self.0.is_full() {
            return;
        }
        let at = found.unwrap_or_else(|| {
            self.0.push(Chosen { floor, card, by, times: [0; EFFECT_MODES] });
            self.0.len() - 1
        });
        let n = &mut self.0.as_mut_slice()[at].times[mode as usize];
        *n = n.saturating_add(1);
    }

    /// Forgets the effects that have no step of their card left on `stack`.
    pub(in crate::kernel) fn settle(&mut self, stack: &[Frame]) {
        while let Some(a) = self.0.last() {
            let mut own = stack.iter().skip(a.floor as usize).take_while(|f| belongs(f, a.card));
            if own.any(|f| matches!(f, Frame::Card(_))) {
                return;
            }
            self.0.pop();
        }
    }

    /// Leaves what `viewer` chose: a mode is told to nobody else until the effect acts on it.
    pub(in crate::kernel) fn keep_only(&mut self, viewer: Player) {
        let all = *self;
        *self = Answers::default();
        all.0.as_slice().iter().filter(|a| a.by == viewer).for_each(|&a| self.0.push(a));
    }
}

impl State {
    /// How often each mode was chosen, by the player who decides now, in the effect that asks.
    pub(in crate::kernel) fn answered(&self) -> [u8; EFFECT_MODES] {
        let none = [0; EFFECT_MODES];
        let (Some(d), Some((_, below))) = (self.decision(), self.stack.as_slice().split_last()) else { return none };
        let Asker::Card(card) = d.kind.asker else { return none };
        let all = self.answers.0.as_slice();
        if all.is_empty() {
            return none;
        }
        let floor = floor(below, card);
        all.iter().find(|a| (a.floor, a.card, a.by) == (floor, card, d.actor)).map_or(none, |a| a.times)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision::Choice;
    use crate::ids::{id, Boon};
    use crate::selfcheck::kit::{Game, P0, P1};
    use crate::turn::Step;
    use crate::zones::Loc;

    /// Count's second question, after `first`.
    fn count(first: Choice, hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Count", "Torturer", "Bard"]);
        g.arrange(P0, &[&[id::COUNT], hand].concat(), &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::COUNT);
        g.step(first);
        g
    }

    /// Both players' views, the decider's first.
    fn views(g: &Game) -> [[u8; EFFECT_MODES]; 2] {
        let actor = g.s.decision().expect("in progress").actor;
        [actor, actor.other()].map(|p| g.s.observe(p).answered())
    }

    const NONE: [u8; EFFECT_MODES] = [0; EFFECT_MODES];

    /// A Count played while another Count waits for its second answer: the inner one starts with no
    /// mode chosen and counts its own, and the outer one's are there again afterwards.
    #[test]
    fn an_effect_inside_another_has_modes_of_its_own() {
        let mut g = count(Choice::Mode(2), &[id::COUNT, id::ESTATE]);
        assert_eq!(views(&g), [[0, 0, 1, 0, 0, 0], NONE]);
        let inner = g.slot(id::COUNT);
        let play = Step::Play { owner: P0, card: inner, from: Loc::Hand(P0), by: None, times: 1, repeats_last: true };
        g.run_steps(&[play]);
        assert_eq!((g.asks(), views(&g)), (Some((P0, Asker::Card(id::COUNT), 0)), [NONE; 2]));
        g.step(Choice::Mode(1));
        assert_eq!((views(&g), g.s.answers.0.len()), ([[0, 1, 0, 0, 0, 0], NONE], 2));
        g.step(Choice::Mode(0));
        assert_eq!((views(&g), g.s.answers.0.len()), ([[0, 0, 1, 0, 0, 0], NONE], 1));
        g.step(Choice::Mode(0));
        assert_eq!(g.s.answers, Answers::default(), "nothing is kept once the effects are over");
    }

    /// The Sky's Gift received twice over that Count: neither takes the other's mode, nor Count's.
    #[test]
    fn a_boon_received_twice_is_two_effects() {
        let mut g = count(Choice::Mode(2), &[id::ESTATE; 6]);
        let sky = (0..12).map(Boon).find(|b| b.id() == id::THE_SKYS_GIFT);
        let receive = Step::ReceiveBoon { player: P0, held: sky };
        g.run_steps(&[receive, receive]);
        for _ in 0..2 {
            assert_eq!((g.asks().map(|a| a.1), views(&g)), (Some(Asker::Card(id::THE_SKYS_GIFT)), [NONE; 2]));
            g.step(Choice::Mode(0));
            while g.asks().is_some_and(|a| a.2 != 0 && a.1 == Asker::Card(id::THE_SKYS_GIFT)) {
                assert_eq!(views(&g), [[1, 0, 0, 0, 0, 0], NONE]);
                g.step(g.legal()[0]);
            }
        }
        assert_eq!((g.asks().map(|a| a.1), views(&g)), (Some(Asker::Card(id::COUNT)), [[0, 0, 1, 0, 0, 0], NONE]));
    }

    /// Torturer asks the other player: the modes are of the player who chose them.
    #[test]
    fn the_modes_are_of_the_player_who_chose() {
        let mut g = Game::new(&["Torturer"]);
        g.arrange(P0, &[id::TORTURER], &[id::COPPER; 3], &[], &[]);
        g.arrange(P1, &[id::COPPER, id::ESTATE, id::SILVER], &[], &[], &[]);
        g.action_phase();
        g.play(id::TORTURER);
        g.step(Choice::Mode(0));
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::TORTURER), 2)));
        assert_eq!(views(&g), [[1, 0, 0, 0, 0, 0], NONE]);
    }
}
