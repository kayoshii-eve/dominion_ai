//! Paused computations and the run loop.
//!
//! `Frame` is one paused computation, as plain data (ADR 0004). The stack of frames in
//! `State::stack` is the whole paused position. `step` answers the top frame and runs until the
//! next decision that the caller must see.

use crate::card::Fired;
use crate::cards::CardFrame;
use crate::chance::Chance;
use crate::decision::{Asker, Choice, Decision, DecisionKind, Illegal, Legal, Selects, Status};
use crate::ids::{CardId, Player, Slot};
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
    /// The self-check's measurements, taken at each flush when present. Outside the state, so
    /// measuring changes no game.
    measure: Option<Measure>,
}

/// Highest values seen at a flush: the frame stack, pending entries, live and pinned in-play
/// records (`Zones::records`), and the longest deck.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Measure {
    pub(crate) stack: usize,
    pub(crate) pending: usize,
    pub(crate) records: usize,
    pub(crate) pinned: usize,
    pub(crate) deck: usize,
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

    /// Every item in the order pushed, emptying the list.
    fn drain_in_order(&mut self) -> impl Iterator<Item = T> {
        let items: Vec<T> = self.inline.as_slice().iter().copied().chain(self.more.drain(..)).collect();
        self.inline = Inline::default();
        items.into_iter()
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
        Steps { planned: Spill::new(), deferred: Spill::new(), measure: None }
    }

    /// A `Steps` that records the highest values the self-check reports.
    pub(in crate::kernel) fn measuring() -> Steps {
        Steps { measure: Some(Measure::default()), ..Steps::new() }
    }

    pub(in crate::kernel) fn measured(&self) -> Option<Measure> {
        self.measure
    }

    /// Frames planned and not flushed yet.
    pub(in crate::kernel) fn planned(&self) -> usize {
        self.planned.len()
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
        if self.deferred.len() > 0 {
            for d in self.deferred.drain_in_order() {
                s.pending.add(d.owner, d.when, d.next_turn, d.host, d.frame);
            }
        }
        if let Some(m) = &mut self.measure {
            let (records, pinned) = s.zones.records(s.pending.hosts());
            let deck = [Player::P0, Player::P1].map(|p| s.zones.size(crate::zones::Loc::Deck(p)) as usize);
            m.stack = m.stack.max(s.stack.len());
            m.pending = m.pending.max(s.pending.len());
            m.records = m.records.max(records);
            m.pinned = m.pinned.max(pinned);
            m.deck = m.deck.max(deck[0]).max(deck[1]);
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
    /// An `after` frame, which receives the outcome of the step just above it (B10).
    fn is_after(&self) -> bool {
        false
    }
    /// A `pick` frame, which completes with what it holds when no pick is legal (G3).
    fn is_pick(&self) -> bool {
        false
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
    let spec = p.set(s);
    let selected = s.zones.selected(p.subject());
    let picked = selected.total();
    if picked >= spec.min as u16 {
        out.push(Choice::Stop);
    }
    if picked < spec.max as u16 {
        let floor = selected.iter().last().map_or(Slot::FIRST, |(k, _)| k);
        s.zones.kinds_in(spec.from, floor, &mut |k| {
            if p.allows(s, k) {
                out.push(Choice::Card(s.id(k)));
            }
        });
    }
}

/// Whether a pick other than Stop is legal now.
fn can_pick<C, P: Selects<C>>(p: &P, s: &State) -> bool {
    let mut legal = Legal::EMPTY;
    pick_legal::<C, P>(p, s, &mut legal);
    legal.as_slice().iter().any(|&c| c != Choice::Stop)
}

/// Validates `c` against `pick_legal` and marks the picked card. `true` when the set is complete.
/// A pick frame completes (and calls `take`) whenever no pick is legal under `allows`, so the
/// marks in `Own::selected` never outlive it.
pub(crate) fn apply_pick<C, P: Selects<C>>(p: &P, s: &mut State, c: Choice) -> Result<bool, Illegal> {
    let mut legal = Legal::EMPTY;
    pick_legal::<C, P>(p, s, &mut legal);
    if legal.is_empty() {
        return Ok(true);
    }
    if !legal.contains(c) {
        return Err(Illegal::NotOffered(c));
    }
    let Choice::Card(id) = c else { return Ok(true) };
    let from = p.set(s).from;
    if let Some(k) = s.slot_of(id) {
        s.zones.select(from, k);
    }
    Ok(!can_pick::<C, P>(p, s))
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

    fn is_after(&self) -> bool {
        matches!(self, Frame::Card(c) if c.is_after())
    }

    fn is_pick(&self) -> bool {
        matches!(self, Frame::Card(c) if c.is_pick())
    }
}

impl State {
    /// The pending decision, or the result.
    pub fn status(&self) -> Status {
        if let Some(r) = self.result {
            return Status::Over(r);
        }
        let asking = self.stack.last().and_then(|top| top.asking(self));
        let a = asking.expect("a game in progress is paused at a decision: the run loop stops only there");
        Status::Decide(Decision { actor: self.actor(a.subject), subject: a.subject, kind: a.kind })
    }

    /// The pending decision's legal choices. Empty when the game is over.
    pub fn legal(&self) -> Legal {
        let mut out = Legal::EMPTY;
        if let (None, Some(top)) = (self.result, self.stack.last()) {
            top.legal(self, &mut out);
        }
        out
    }

    /// Answers the pending decision and runs to the next one. On `Err` the state is unchanged:
    /// `answer` parses and checks `allows` before any step is planned, and the popped frame is
    /// pushed back.
    pub fn step(&mut self, c: Choice, chance: &mut dyn Chance) -> Result<(), Illegal> {
        self.step_with(c, chance, &mut Steps::new())
    }

    /// `step` with the caller's `Steps`, which the self-check passes to measure.
    pub(in crate::kernel) fn step_with(
        &mut self,
        c: Choice,
        chance: &mut dyn Chance,
        steps: &mut Steps,
    ) -> Result<(), Illegal> {
        if self.result.is_some() {
            return Err(Illegal::GameOver);
        }
        let top = self.stack.pop().expect("a game in progress is paused at a decision");
        match top.answer(self, steps, c) {
            Err(e) => {
                self.stack.push(top);
                return Err(e);
            }
            Ok(Answered::MorePicks) => self.stack.push(top),
            Ok(Answered::Done) => {}
        }
        steps.flush(self);
        self.run_with(chance, steps);
        Ok(())
    }

    /// The decision the actor faces. `None` when the game is over.
    pub fn decision(&self) -> Option<Decision> {
        match self.status() {
            Status::Decide(d) => Some(d),
            Status::Over(_) => None,
        }
    }

    /// The run loop. Pops the top frame until a decision needs the caller or the game is over.
    /// A frame that asks nothing proceeds (a step, a `then`, a turn phase). A frame that asks
    /// with no legal choice ends, except a pick, which completes with what it holds; with one
    /// legal choice and `Rules::auto_single`, the engine answers it and nothing records it (G7);
    /// otherwise the frame goes back on top and the loop returns. An empty stack starts the
    /// next turn. After each frame, the steps it planned go on the stack in written order.
    ///
    /// A step whose next frame below is an `after` continuation pushes `Deliver(outcome)` under
    /// the windows the step opens, so the outcome reaches its continuation after those windows
    /// and no other step can replace it (B10).
    pub(crate) fn run(&mut self, chance: &mut dyn Chance) {
        self.run_with(chance, &mut Steps::new());
    }

    /// `run` with a `Steps` that the loop empties at every turn and so reuses.
    pub(in crate::kernel) fn run_with(&mut self, chance: &mut dyn Chance, steps: &mut Steps) {
        loop {
            if self.result.is_some() {
                return;
            }
            let Some(top) = self.stack.pop() else {
                self.stack.push(Frame::Engine(EngineFrame::StartTurn));
                continue;
            };
            if top.asking(self).is_none() {
                top.proceed(self, steps, chance);
            } else {
                let mut legal = Legal::EMPTY;
                top.legal(self, &mut legal);
                match legal.as_slice() {
                    [] if top.is_pick() => {
                        let _ = top.answer(self, steps, Choice::Stop);
                    }
                    [] => {}
                    &[only] if self.rules.auto_single => {
                        let answered = top.answer(self, steps, only).expect("the only legal choice is accepted");
                        if answered == Answered::MorePicks {
                            self.stack.push(top);
                        }
                    }
                    _ => {
                        self.stack.push(top);
                        return;
                    }
                }
            }
            steps.flush(self);
        }
    }

    /// Who chooses for `subject` now: the controller of the current turn when `subject` is the
    /// turn's player (Possession, Dominion-Alchemy-Rules p.5), else `subject`.
    pub(crate) fn actor(&self, subject: Player) -> Player {
        if subject == self.turn.player {
            self.turn.controller
        } else {
            subject
        }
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
