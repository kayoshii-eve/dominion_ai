//! Paused computations and the run loop.
//!
//! `Frame` is one paused computation, as plain data (ADR 0004). The stack of frames in
//! `State::stack` is the whole paused position. `step` answers the top frame and runs until the
//! next decision that the caller must see.

use crate::card::Fired;
use crate::cards::CardFrame;
use crate::chance::Chance;
use crate::decision::{Asker, Choice, Decision, DecisionKind, Illegal, Legal, Selects, Status};
use crate::ids::{CardId, Player};
use crate::state::{Inline, State, STACK_CAP};
use crate::turn::{EngineFrame, Outcome, When};
use crate::zones::PlayRef;

/// One paused computation: the turn structure's and the engine's steps (`Engine`) or a card's
/// pause (`Card`). `CardFrame` has one variant per registered card, so a pause struct that is
/// not listed in its card's `frames!` has no `Into<CardFrame>` and cannot be planned.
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

/// Steps one hook writes before `Steps` spills to the heap. `Steps` lives outside the state and
/// is never cloned, so it has no hard limit: a hook that writes more (a loop over a zone) moves
/// to a `Vec` and costs one allocation. The bound that matters is the frame stack after `flush`
/// (`STACK_CAP`), checked there at run time (B10).
pub(crate) const STEPS_INLINE: usize = 32;

/// The steps one hook wrote, in order, and the later effects it registered. Lives outside the
/// state, for the duration of one hook. Only the engine makes one (`Steps::new` is hidden from
/// `cards/`), so card code cannot run a hook or `pick_answer` on its own.
pub(crate) struct Steps {
    planned: Spill<Frame>,
    deferred: Spill<Deferred>,
}

/// An inline list that moves on to a `Vec` when full.
struct Spill<T: Copy + Default> {
    inline: Inline<T, STEPS_INLINE>,
    more: Vec<T>,
}

impl<T: Copy + Default> Spill<T> {
    fn new() -> Spill<T> {
        Spill { inline: Inline::default(), more: Vec::new() }
    }

    fn len(&self) -> usize {
        self.inline.len() + self.more.len()
    }

    fn push(&mut self, x: T) {
        if self.inline.is_full() {
            self.more.push(x);
        } else {
            self.inline.push(x);
        }
    }

    fn pop(&mut self) -> Option<T> {
        self.more.pop().or_else(|| self.inline.pop())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Deferred {
    owner: Player,
    host: Option<PlayRef>,
    when: When,
    next_turn: bool,
    /// `None`: an entry that only keeps `host` in play (`Plan::hold_until_next_turn`).
    frame: Option<Frame>,
}

impl Steps {
    pub(in crate::kernel) fn new() -> Steps {
        Steps { planned: Spill::new(), deferred: Spill::new() }
    }

    pub(crate) fn push(&mut self, f: Frame) {
        self.planned.push(f);
    }

    pub(crate) fn defer(
        &mut self,
        owner: Player,
        host: Option<PlayRef>,
        when: When,
        next_turn: bool,
        frame: Option<CardFrame>,
    ) {
        self.deferred.push(Deferred { owner, host, when, next_turn, frame: frame.map(Frame::Card) });
    }

    /// Moves the planned steps onto the stack and the deferred effects into `State::pending`,
    /// merging each with an identical one already there (`Pending::add`).
    ///
    /// The run-time check of the stack bound lives here: before pushing, the stack must have
    /// room for every planned step. Setup's `stack_bound` is meant to make a failure
    /// unreachable; until the kernel unit derives it from the real frames and measures it, this
    /// assertion is the guard, and it names the capacity table row.
    pub(crate) fn flush(&mut self, s: &mut State) {
        assert!(
            s.stack.len() + self.planned.len() <= STACK_CAP,
            "frame stack would pass STACK_CAP: the stack_bound row of the capacity table is wrong"
        );
        self.flush_planned(&mut s.stack);
        while let Some(d) = self.deferred.pop() {
            s.pending.add(d.owner, d.when, d.next_turn, d.host, d.frame);
        }
    }

    /// The first step written ends on top: pushed in reverse, popped in written order.
    fn flush_planned<const N: usize>(&mut self, stack: &mut Inline<Frame, N>) {
        while let Some(f) = self.planned.pop() {
            stack.push(f);
        }
    }
}

/// What a continuation receives from the engine: a step's outcome (`After`) or a firing
/// (`Later`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Delivery {
    Outcome(Outcome),
    Fired(Fired),
}

impl Delivery {
    pub(crate) fn outcome(self) -> Outcome {
        match self {
            Delivery::Outcome(o) => o,
            Delivery::Fired(_) => unreachable!("the engine delivers an Outcome to an After frame"),
        }
    }

    pub(crate) fn fired(self) -> Fired {
        match self {
            Delivery::Fired(f) => f,
            Delivery::Outcome(_) => unreachable!("the engine delivers Fired to a Later frame"),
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
    /// Resumes an `After` or `Later` frame with what the engine hands it.
    fn deliver(self, s: &State, steps: &mut Steps, d: Delivery) {
        unreachable!("engine frames receive no delivery")
    }
    /// For a `later` frame in `State::pending`: whether the window's event concerns it.
    fn wants(&self, s: &State, f: &Fired) -> bool {
        true
    }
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
pub(crate) fn pick_legal<C, P: Selects<C>>(p: &P, s: &State, out: &mut Legal) {
    todo!("from p.set(s), s.zones.selected(subject), s.zones.kinds_in")
}

/// Validates `c` against `pick_legal` and marks the picked card. `true` when the set is complete.
/// A pick frame completes (and calls `take`) whenever no pick is legal under `allows`, so the
/// marks in `Own::selected` never outlive it.
pub(crate) fn apply_pick<C, P: Selects<C>>(p: &P, s: &mut State, c: Choice) -> Result<bool, Illegal> {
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

    fn deliver(self, s: &State, steps: &mut Steps, d: Delivery) {
        match self {
            Frame::Engine(f) => f.deliver(s, steps, d),
            Frame::Card(f) => f.deliver(s, steps, d),
        }
    }

    fn wants(&self, s: &State, f: &Fired) -> bool {
        match self {
            Frame::Engine(_) => true,
            Frame::Card(c) => c.wants(s, f),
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
    ///     let mut steps = Steps::new();
    ///     match top.asking(self) {
    ///       None => top.proceed(self, &mut steps, chance),   // a step, a Then, a turn phase
    ///       Some(_) => {
    ///         count legal choices, stopping at 2
    ///         0 => a pick frame completes with what it has; any other frame ends
    ///         1 if rules.auto_single => top.answer(the only choice)   // G7; not logged
    ///         _ => { stack.push(top); return }                 // the caller decides
    ///       }
    ///     }
    ///     steps.flush(self)
    ///   }
    ///
    /// A step whose next frame below is an `after` continuation pushes `Deliver(outcome)` under
    /// the windows the step opens, so the outcome reaches its continuation after those windows
    /// and no other step can replace it (B10).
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
    /// Only the flush is tested; the loop that pops the stack is todo!() until the kernel unit.
    /// Past `STEPS_INLINE` the plan spills to the heap and keeps its order.
    #[test]
    fn plan_runs_in_written_order() {
        let n = STEPS_INLINE as u8 + 3;
        let mut steps = Steps::new();
        for i in 0..n {
            steps.push(counter(i));
        }
        let mut stack: Inline<Frame, 64> = Inline::default();
        steps.flush_planned(&mut stack);
        let popped: Vec<Frame> = core::iter::from_fn(|| stack.pop()).collect();
        assert_eq!(popped, (0..n).map(counter).collect::<Vec<_>>());
    }
}
