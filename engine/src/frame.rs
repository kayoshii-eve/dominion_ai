//! Paused computations and the run loop.
//!
//! `Frame` is one paused computation, as plain data (ADR 0004). The stack of frames in
//! `State::stack` is the whole paused position. `step` answers the top frame and runs until the
//! next decision that the caller must see.

use crate::card::{completed, Hook, Me};
use crate::cards::CardFrame;
use crate::chance::Chance;
use crate::decision::{Asker, Choice, Decision, DecisionKind, Illegal, Legal, Selects, Status};
use crate::ids::{CardId, Player};
use crate::state::{HostSet, Inline, PendingEffect, State};
use crate::turn::{EngineFrame, When};

/// One paused computation: the turn structure's and the engine's steps (`Engine`) or a card's
/// pause (`Card`). `CardFrame` has one variant per registered card, so a pause struct that is
/// not listed in its card's `frames!` has no `Into<Frame>` and cannot be planned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Frame {
    Engine(EngineFrame),
    Card(CardFrame),
}

impl Default for Frame {
    fn default() -> Frame {
        Frame::Engine(EngineFrame::Idle)
    }
}

/// Search copies the stack with every clone. A pause struct that grows `Frame` past this fails
/// to compile.
pub(crate) const FRAME_MAX: usize = 16;
const _: () = assert!(core::mem::size_of::<Frame>() <= FRAME_MAX);

/// Most steps one hook may write. A hook's step count is fixed by its code path, so the
/// bound is checked by each card's tests, not by game state (design document F4).
pub(crate) const PLAN_CAP: usize = 8;

/// The steps one hook wrote, in order, and the deferred effects it registered. Lives outside
/// the state, for the duration of one hook.
#[derive(Default)]
pub(crate) struct Steps {
    planned: Inline<Frame, PLAN_CAP>,
    deferred: Inline<Deferred, 2>,
}

#[derive(Clone, Copy, Default)]
struct Deferred {
    me: Me,
    when: Option<When>,
    frame: Frame,
}

impl Steps {
    pub(crate) fn push(&mut self, f: Frame) {
        self.planned.push(f);
    }

    pub(crate) fn defer(&mut self, me: Me, when: When, frame: Frame) {
        self.deferred.push(Deferred { me, when: Some(when), frame });
    }

    /// Moves the planned steps onto the stack and the deferred effects into `State::pending`,
    /// each hosted by `me.host`.
    pub(crate) fn flush(&mut self, s: &mut State) {
        self.flush_planned(&mut s.stack);
        while let Some(d) = self.deferred.pop() {
            let when = d.when.expect("deferred effects are made by Steps::defer");
            let hosts = HostSet(1 << d.me.host.ix);
            s.pending.push(PendingEffect { player: d.me.owner, when, hosts, frame: d.frame });
        }
    }

    /// The first step written ends on top: pushed in reverse, popped in written order.
    fn flush_planned<const N: usize>(&mut self, stack: &mut Inline<Frame, N>) {
        while let Some(f) = self.planned.pop() {
            stack.push(f);
        }
    }
}

/// What every frame type provides to the run loop. Implemented by `frames!` for card frames
/// and by hand for `EngineFrame`; card authors never implement it.
pub(crate) trait Paused: Copy {
    /// `Some` when the frame waits for a decision; `None` when it runs as soon as it is on top.
    fn asking(&self, s: &State) -> Option<Asking>;
    fn legal(&self, s: &State, out: &mut Legal);
    fn answer(self, s: &mut State, steps: &mut Steps, c: Choice) -> Result<Answered, Illegal>;
    fn proceed(self, s: &mut State, steps: &mut Steps, chance: &mut dyn Chance);
}

/// After an answer: the frame is done, or it stays for another pick of a set (G3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Answered {
    Done,
    MorePicks,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Asking {
    pub(crate) subject: Player,
    pub(crate) kind: DecisionKind,
}

/// Legal picks of a set in progress: kinds in the source not yet selected, from the highest
/// selected kind up, that `allows`; plus Stop once `min` are picked.
pub(crate) fn pick_legal<P: Selects>(p: &P, s: &State, out: &mut Legal) {
    todo!("from p.set(s), s.zones.selected(subject), s.zones.kinds_in")
}

/// Applies one pick. A kind marks one card and the frame stays; Stop, or reaching `max` or
/// running out of candidates, completes the set and calls `take` once with the selection.
pub(crate) fn pick_answer<P: Selects>(p: P, s: &mut State, steps: &mut Steps, c: Choice) -> Result<Answered, Illegal> {
    let spec = p.set(s);
    if !apply_pick(&p, s, c)? {
        return Ok(Answered::MorePicks);
    }
    let count = s.zones.selected(p.subject()).total() as u8;
    let _spent = p.take(Hook::new(&*s, steps), completed(spec.from, count));
    Ok(Answered::Done)
}

/// Validates `c` against `pick_legal` and marks the picked card. `true` when the set is complete.
fn apply_pick<P: Selects>(p: &P, s: &mut State, c: Choice) -> Result<bool, Illegal> {
    todo!("on a kind: s.zones.select(p.set(s).from, kind); Stop, max reached, or none left: complete")
}

impl Paused for Frame {
    fn asking(&self, s: &State) -> Option<Asking> {
        match self {
            Frame::Engine(f) => f.asking(s),
            Frame::Card(f) => f.asking(s),
        }
    }

    fn legal(&self, s: &State, out: &mut Legal) {
        match self {
            Frame::Engine(f) => f.legal(s, out),
            Frame::Card(f) => f.legal(s, out),
        }
    }

    fn answer(self, s: &mut State, steps: &mut Steps, c: Choice) -> Result<Answered, Illegal> {
        match self {
            Frame::Engine(f) => f.answer(s, steps, c),
            Frame::Card(f) => f.answer(s, steps, c),
        }
    }

    fn proceed(self, s: &mut State, steps: &mut Steps, chance: &mut dyn Chance) {
        match self {
            Frame::Engine(f) => f.proceed(s, steps, chance),
            Frame::Card(f) => f.proceed(s, steps, chance),
        }
    }
}

impl State {
    /// The pending decision, or the result.
    pub fn status(&self) -> Status {
        todo!("result if over, else the top frame's `asking` with actor = controller(subject)")
    }

    /// The pending decision's legal choices.
    pub fn legal(&self) -> Legal {
        todo!("top frame's `legal`")
    }

    /// Answers the pending decision and runs to the next one. On `Err` the state is unchanged:
    /// `answer` parses and checks `allows` before any step is planned, and the popped frame is
    /// pushed back.
    pub fn step(&mut self, c: Choice, chance: &mut dyn Chance) -> Result<(), Illegal> {
        todo!("pop top; answer into fresh Steps; MorePicks: push it back; flush; self.run(chance)")
    }

    /// The decision the actor faces. `None` when the game is over.
    pub fn decision(&self) -> Option<Decision> {
        match self.status() {
            Status::Decide(d) => Some(d),
            Status::Over(_) => None,
        }
    }

    /// The run loop.
    ///
    /// Pseudocode:
    ///   loop {
    ///     if game over: return
    ///     let Some(top) = stack.pop() else { push the next turn's frames; continue }
    ///     let mut steps = Steps::default();
    ///     match top.asking(self) {
    ///       None => top.proceed(self, &mut steps, chance),   // a step, a Then, a turn phase
    ///       Some(_) => {
    ///         count legal choices, stopping at 2
    ///         0 => {}                                          // nothing to choose: it ends
    ///         1 if rules.auto_single => top.answer(the only choice)   // G7; not logged
    ///         _ => { stack.push(top); return }                 // the caller decides
    ///       }
    ///     }
    ///     steps.flush(&mut stack); move steps' deferred effects into pending
    ///   }
    pub(crate) fn run(&mut self, chance: &mut dyn Chance) {
        todo!()
    }

    /// Who chooses for `subject` now: the controller of the current turn when `subject` is the
    /// turn's player (Possession, Dominion-Alchemy-Rules p.5), else `subject`.
    pub(crate) fn actor(&self, subject: Player) -> Player {
        todo!()
    }
}

/// Builds `DecisionKind` for a card pause at `step` in its card's frame list.
pub(crate) fn card_kind(card: CardId, step: u8) -> DecisionKind {
    DecisionKind { asker: Asker::Card(card), step }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turn::{Counter, Step};

    fn counter(n: u8) -> Frame {
        Frame::Engine(EngineFrame::Step(Step::Counter(Counter::Coins(n))))
    }

    /// G1: the step written first is on top of the stack after a flush, so it runs first.
    #[test]
    fn plan_runs_in_written_order() {
        let mut steps = Steps::default();
        for n in 1..=3 {
            steps.push(counter(n));
        }
        let mut stack: Inline<Frame, 4> = Inline::default();
        steps.flush_planned(&mut stack);
        let popped: Vec<Frame> = core::iter::from_fn(|| stack.pop()).collect();
        assert_eq!(popped, vec![counter(1), counter(2), counter(3)]);
    }
}
