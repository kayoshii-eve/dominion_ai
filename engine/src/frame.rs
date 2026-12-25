//! Paused computations and the run loop.
//!
//! `Frame` is one paused computation, as plain data (ADR 0004). The stack of frames in
//! `State::stack` is the whole paused position. `step` answers the top frame and runs until the
//! next decision that the caller must see.

use crate::card::{Fired, Me, PlayAt, PlayId};
use crate::cards::CardFrame;
use crate::chance::Chance;
use crate::decision::{Asker, Choice, Decision, DecisionKind, Illegal, Legal, Selects, Status};
use crate::ids::{Boon, CardId, Cost, Player, Slot, Types};
use crate::state::{GroupEffect, Inline, Life, Pending, Policy, Share, State, STACK_CAP};
use crate::turn::{
    offers_coffers, offers_debt, pay_off_debt, spend_coffers, spend_villager, About, ActionPhase, Buys, ChooseWay,
    EngineFrame, Leaving, MayAct, NightPhase, Outcome, Source, Step, Treasures, TurnKind, When, WhichFirst, Window,
};
use crate::zones::{Counts, Group, Loc, PlayRef};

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
/// to compile. Of the 12 bytes the engine's tag and the card's take one each, so a card's `enum
/// Frame` has 10: a `Me` takes 5 of them, a handle 2.
pub(crate) const FRAME_MAX: usize = 12;
const _: () = assert!(core::mem::size_of::<Frame>() <= FRAME_MAX);

/// Steps one hook writes before `Steps` spills to the heap. `Steps` lives outside the state and
/// is never cloned, so it has no hard limit: a hook that writes more (a loop over a zone) moves
/// to a `Vec` and costs one allocation. The bound that matters is the frame stack after `flush`
/// (`STACK_CAP`), checked there at run time (B10).
pub(crate) const STEPS_INLINE: usize = 32;

/// In test builds, the passes one run of the loop may make before it fails. A loop that never
/// reaches a decision (a forced-decision rule that never fires, an attack loop that never ends, a
/// play that never happens) then fails its test instead of hanging the run. The draw cap of the
/// tests' chance source (`selfcheck::Capped`) sees such a loop only while it keeps drawing. One
/// step covers at most two turns (A1), and every test passes with a cap of 500.
#[cfg(test)]
const TEST_PASSES: u32 = 10_000;

/// The steps one hook wrote, in order, and the later effects it registered. Lives outside the
/// state, for the duration of one hook. Only the engine makes one (`Steps::new` is hidden from
/// `cards/`), so card code cannot run a hook or `pick_answer` on its own.
pub(crate) struct Steps {
    planned: Spill<Frame>,
    deferred: Spill<Deferred>,
    /// The self-check's measurements, taken at each flush when present. Outside the state, so
    /// measuring changes no game.
    measure: Option<Measure>,
    /// With `measure`: the decisions the run loop answered itself (one legal choice, `auto_single`)
    /// and their answers, since the last `take_auto`, for the self-check's counts.
    auto: Vec<Auto>,
    /// The effects of set-aside groups registered since the last flush (`Plan::keep_group`).
    groups: Vec<GroupEffect>,
    /// Whether what the running play sets up for a later turn stands (`lasts`).
    lasts: bool,
    /// With `measure`: the turns started since the last `take_started`, for the self-check's
    /// record of the effects a turn starts with.
    started: Vec<Started>,
    /// With `measure`: the turns whose start-of-turn window closed since the last `take_opened`,
    /// by number, with what their players have then.
    opened: Vec<(u16, Counters)>,
    /// With `measure`: the players an Attack reached since the last `take_hits`, by the card
    /// whose instructions attack, each with whether it had a card in its deck or discard pile.
    hits: Vec<(CardId, Player, bool)>,
}

/// What the player of a turn has: the counters of the turn, their Debt, and the sizes of the
/// zones a start-of-turn effect draws from, discards from or calls from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Counters {
    pub actions: i64,
    pub buys: i64,
    pub coins: i64,
    pub debt: i64,
    pub coffers: i64,
    pub villagers: i64,
    pub minus_card: bool,
    pub minus_coin: bool,
    pub hand: i64,
    /// Deck and discard pile together: what the player can draw.
    pub to_draw: i64,
    pub tavern: i64,
}

impl Counters {
    pub(crate) fn of(s: &State) -> Counters {
        let (t, p) = (&s.turn, s.turn.player);
        let size = |loc| i64::from(s.size(loc));
        Counters {
            actions: t.actions.into(),
            buys: t.buys.into(),
            coins: t.coins.into(),
            debt: s.tokens[p.index()].debt.into(),
            coffers: s.tokens[p.index()].coffers.into(),
            villagers: s.tokens[p.index()].villagers.into(),
            minus_card: s.has_minus_card(p),
            minus_coin: s.has_minus_coin(p),
            hand: size(Loc::Hand(p)),
            to_draw: size(Loc::Deck(p)) + size(Loc::Discard(p)),
            tavern: size(Loc::Tavern(p)),
        }
    }
}

/// The start of a turn, before its first effect: what waits, and the cards in play.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Started {
    pub player: Player,
    pub pending: Pending,
    pub in_play: [Counts; Player::COUNT],
    pub number: u16,
    pub has: Counters,
}

/// A decision the run loop answered itself, with what the self-check's counters read of the
/// state it was asked in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Auto {
    pub decision: Decision,
    pub choice: Choice,
    pub turn: TurnKind,
    /// The number of the turn it was asked in: one step can end a turn and start the next.
    pub number: u16,
    /// Whose turn that was.
    pub player: Player,
    /// The play whose card asked it (`State::deciding_play`).
    pub play: Option<Me>,
    /// The types and the cost the card the choice names had when it was asked (`State::named`): the
    /// state after the step may be in the next turn.
    pub card: Option<(Types, Cost)>,
    /// The plays of its turn before it.
    pub plays: u16,
}

/// Highest values seen at a flush: the frame stack, pending entries, live and pinned in-play
/// records (`Zones::records`), and the longest deck. And the set picks that closed below their
/// effective minimum (`pick_legal`), which the self-check reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Measure {
    pub(crate) stack: usize,
    pub(crate) pending: usize,
    pub(crate) records: usize,
    pub(crate) pinned: usize,
    pub(crate) deck: usize,
    pub(crate) short_sets: usize,
    /// Extra turns started: Outpost turns, then possessed turns.
    pub(crate) extra_turns: [usize; 2],
    /// Extra turns that left the queue untaken by the 2023 limits: Outpost turns, then possessed
    /// turns.
    pub(crate) extra_turns_not_taken: [usize; 2],
    /// The longest queue of extra turns waiting (`ExtraTurns::queue`, capacity 4).
    pub(crate) queue: usize,
    /// Times a play followed its card's own instructions, and those of them that were not the
    /// play's first (Reckless).
    pub(crate) followed: u64,
    pub(crate) followed_again: u64,
    /// Cards returned from play to their pile (Reckless).
    pub(crate) returned: u64,
    /// Own triggers of moved cards fired (`Live::Moved`), for a trash, a gain, a discard and a discard from play, by the
    /// player each acted for.
    pub(crate) own_fired: [[u64; Player::COUNT]; 4],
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
    /// The play it hangs on, and the card that play set aside in a shared group. `None`: on no card.
    play: Option<(Me, Option<Slot>)>,
    when: When,
    policy: Policy,
    /// `None`: an entry that only keeps its card in play (`Plan::hold_until_next_turn`).
    frame: Option<CardFrame>,
}

impl Steps {
    pub(in crate::kernel) fn new() -> Steps {
        Steps {
            planned: Spill::new(),
            deferred: Spill::new(),
            measure: None,
            auto: Vec::new(),
            lasts: true,
            groups: Vec::new(),
            started: Vec::new(),
            opened: Vec::new(),
            hits: Vec::new(),
        }
    }

    /// A `Steps` that records the highest values the self-check reports.
    pub(in crate::kernel) fn measuring() -> Steps {
        Steps { measure: Some(Measure::default()), ..Steps::new() }
    }

    pub(in crate::kernel) fn measured(&self) -> Option<Measure> {
        self.measure
    }

    /// The decisions the run loop answered itself since the last call, with their answers.
    pub(in crate::kernel) fn take_auto(&mut self) -> Vec<Auto> {
        std::mem::take(&mut self.auto)
    }

    /// The turns started since the last call, in order.
    pub(in crate::kernel) fn take_started(&mut self) -> Vec<Started> {
        std::mem::take(&mut self.started)
    }

    /// The players Attacks reached since the last call, in order.
    pub(in crate::kernel) fn take_hits(&mut self) -> Vec<(CardId, Player, bool)> {
        std::mem::take(&mut self.hits)
    }

    pub(crate) fn attack_reaches(&mut self, s: &State, card: Slot, victim: Player) {
        if self.measure.is_some() {
            let has = s.size(Loc::Deck(victim)) + s.size(Loc::Discard(victim)) > 0;
            self.hits.push((s.id(card), victim, has));
        }
    }

    /// The turns whose start-of-turn window closed since the last call, in order.
    pub(in crate::kernel) fn take_opened(&mut self) -> Vec<(u16, Counters)> {
        std::mem::take(&mut self.opened)
    }

    /// The start-of-turn window of the turn of `s` closed.
    pub(in crate::kernel) fn window_closed(&mut self, s: &State) {
        if self.measure.is_some() {
            self.opened.push((s.turn.number, Counters::of(s)));
        }
    }

    /// Frames planned and not flushed yet.
    #[cfg(test)]
    pub(in crate::kernel) fn planned(&self) -> usize {
        self.planned.len()
    }

    /// Entries registered and not flushed yet that only keep a card in play.
    #[cfg(test)]
    pub(in crate::kernel) fn holds(&self) -> usize {
        let mut d = self.deferred.inline.as_slice().to_vec();
        d.extend(&self.deferred.more);
        d.iter().filter(|e| e.frame.is_none()).count()
    }

    /// A play follows its card's instructions, `again` when it has followed them before.
    pub(in crate::kernel) fn followed(&mut self, again: bool) {
        if let Some(m) = &mut self.measure {
            m.followed += 1;
            m.followed_again += u64::from(again);
        }
    }

    /// The own trigger of a card moved at `when` fires for `p`.
    pub(in crate::kernel) fn own_fired(&mut self, when: When, p: Player) {
        if let Some(m) = &mut self.measure {
            let at = match when {
                When::Gain => 1,
                When::Discard => 2,
                When::LeavesPlay => 3,
                _ => 0,
            };
            m.own_fired[at][p.index()] += 1;
        }
    }

    /// Clean-up returned `n` cards from play to their pile.
    pub(in crate::kernel) fn returned(&mut self, n: u8) {
        if let Some(m) = &mut self.measure {
            m.returned += u64::from(n);
        }
    }

    /// The turn of `s` started. When measuring, an extra turn is counted.
    pub(in crate::kernel) fn turn_started(&mut self, s: &State) {
        if let Some(m) = &mut self.measure {
            let in_play = [Player::P0, Player::P1].map(|p| s.zones.in_play(p));
            let (player, number) = (s.turn.player, s.turn.number);
            self.started.push(Started { player, pending: s.pending, in_play, number, has: Counters::of(s) });
            match s.turn.kind {
                crate::turn::TurnKind::Normal => {}
                crate::turn::TurnKind::Outpost => m.extra_turns[0] += 1,
                crate::turn::TurnKind::Possessed => m.extra_turns[1] += 1,
            }
        }
    }

    /// Extra turns left the queue untaken (`ExtraTurns::take`).
    pub(in crate::kernel) fn extra_turns_not_taken(&mut self, n: crate::turn::NotTaken) {
        if let Some(m) = &mut self.measure {
            for (total, n) in m.extra_turns_not_taken.iter_mut().zip(n) {
                *total += n as usize;
            }
        }
    }

    /// A set pick closed holding `size` cards. When measuring, counts it if `need`, its
    /// effective minimum, is larger.
    pub(crate) fn closed_set(&mut self, size: u16, need: impl FnOnce() -> u16) {
        if let Some(m) = &mut self.measure {
            if size < need() {
                m.short_sets += 1;
            }
        }
    }

    pub(crate) fn push(&mut self, f: Frame) {
        self.planned.push(f);
    }

    /// Whether what the play now running sets up for a later turn stands (`EngineFrame::Playing`).
    pub(crate) fn lasts(&self) -> bool {
        self.lasts
    }

    pub(crate) fn set_lasts(&mut self, lasts: bool) {
        self.lasts = lasts;
    }

    /// Drops the entries registered since the last flush that last past this turn: a play
    /// repeated by a card that is not in play loses them at the end of the turn (the supplied
    /// page on the February 2025 errata). Entries for this turn stay; they expire with it. One that
    /// already holds (`Life::UntilMyTurn`) goes at once too: until the turn ends nobody can tell,
    /// for the other player takes no turn, buys nothing and plays no Attack in it. A lasting effect
    /// that hears the other player's gains in one's own turn breaks that and must stay to its end.
    pub(crate) fn drop_lasting(&mut self) {
        for d in self.deferred.drain_in_order().filter(|d| d.policy.life == Life::ThisTurn).collect::<Vec<_>>() {
            self.deferred.push(d);
        }
        debug_assert!(self.groups.is_empty(), "a play whose effects are lost strands its group (`Plan::strand_group`)");
    }

    pub(crate) fn defer_group(&mut self, e: GroupEffect) {
        self.groups.push(e);
    }

    /// A later effect of the play `me`, whose card it keeps in play.
    pub(crate) fn defer(&mut self, me: Me, when: When, policy: Policy, frame: Option<CardFrame>) {
        self.defer_for(me, when, policy, frame, None);
    }

    pub(crate) fn defer_for(
        &mut self,
        me: Me,
        when: When,
        policy: Policy,
        frame: Option<CardFrame>,
        aside: Option<Slot>,
    ) {
        self.deferred.push(Deferred { owner: me.owner(), play: Some((me, aside)), when, policy, frame });
    }

    /// A later effect that hangs on no card in play.
    pub(crate) fn defer_this_turn(&mut self, owner: Player, when: When, policy: Policy, frame: Option<CardFrame>) {
        self.deferred.push(Deferred { owner, play: None, when, policy, frame });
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
        s.answers.settle(s.stack.as_slice());
        for e in self.groups.drain(..) {
            s.pending.add_group(e);
        }
        if self.deferred.len() > 0 {
            for d in self.deferred.drain_in_order() {
                let share = d.play.map(|(me, aside)| Share::of(me, aside, s.zones.find(me.host).is_some()));
                s.pending.add(d.owner, d.when, d.policy, share, d.frame);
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
            m.queue = m.queue.max(s.extra.queue.len());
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
    fn deliver(self, _s: &State, _steps: &mut Steps, _d: Delivery) {
        unreachable!("engine frames receive no delivery")
    }
    /// For a `later` frame in `State::pending`: whether the window's event concerns it.
    fn wants(&self, _s: &State, _f: &Fired) -> bool {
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

/// What a frame holds that some player may not know (design document, "フレームが持つ札").
/// Every frame type implements it: `frames!` dispatches to each pause struct of a card, the
/// registry to each card, and `EngineFrame` matches every variant and every step. A pause struct
/// implements it with `holds!`, whose pattern names every field, so neither a pause struct nor a
/// field added to one compiles until it is declared. The observation hides what the declaration
/// says (`observe.rs`), and determinization fills it back.
pub(crate) trait Holds {
    /// Hands `v` each field that names a card only some players may know.
    fn hidden(&mut self, v: &mut dyn Hidden);
}

/// Receives the fields of a frame that only some players may know, one call per field.
pub(crate) trait Hidden {
    /// `card` is the card the `owner` just drew, which has one of `types` and is in `owner`'s
    /// hand. Known to `owner`, to whoever controls `owner`'s turn, and to a player who had seen
    /// its deck position (`zones::Own::drawn_seen`).
    fn drawn(&mut self, owner: Player, types: Types, card: &mut Slot);
    /// `card` is one of several cards `owner` discarded at once, whose own trigger at `when` may
    /// act. Known to `owner` and to whoever controls `owner`'s turn.
    fn discarded(&mut self, _owner: Player, _when: When, _card: &mut Slot) {}
    /// A field that would name a card some player may not know, in a frame that no game of the
    /// cards setup accepts holds at a decision (`what` names it). The observation cannot hide
    /// it, and counts it.
    fn unreached(&mut self, what: &'static str);
    /// A handle to an in-play record. Every player knows which card it names (a card in play is
    /// face up), but its index and generation are the engine's bookkeeping: the observation
    /// rewrites each handle to the records' canonical form (`Zones::canonical_records`).
    fn record(&mut self, _r: &mut PlayRef) {}
    /// The index of the record that repeats a play (`Me::hangs_on`), as `record`.
    fn repeater(&mut self, _ix: &mut u8) {}
}

/// A field type that tells every player the same thing. `Slot` and `Cost` are not: a field
/// of either is declared in `holds!` as a known card or a drawn one.
pub(crate) trait Public {
    /// Hands `v` each handle to an in-play record the field holds (`Hidden::record`).
    fn records(&mut self, _v: &mut dyn Hidden) {}
}

impl Public for Player {}

impl Public for u8 {}

/// Which effects wait is public, so the group a card lies in is too.
impl Public for Group {}

impl Public for bool {}

/// A Boon is turned over face up.
impl Public for Boon {}

impl<T: Public> Public for Option<T> {
    fn records(&mut self, v: &mut dyn Hidden) {
        if let Some(x) = self {
            x.records(v);
        }
    }
}

/// A play: the card is in play, face up, so every player knows what it is and follows. Its
/// handles go to `Hidden::record`.
impl Public for Me {
    fn records(&mut self, v: &mut dyn Hidden) {
        let (host, by) = self.handles();
        let own = usize::from(*by) == host.ix();
        v.record(host);
        if own {
            *by = host.ix() as u8;
        } else {
            v.repeater(by);
        }
    }
}

/// A play that is over, or that a window is about: its card was put into play face up.
impl Public for PlayId {
    fn records(&mut self, v: &mut dyn Hidden) {
        match &mut self.at {
            PlayAt::InPlay(r) | PlayAt::Gone(r) | PlayAt::Over(r) => v.record(r),
            PlayAt::InPlace => {}
        }
    }
}

/// Used by `holds!` on each field of its first list: hands `v` the field's handles to in-play
/// records, if it has any.
pub(crate) fn public<T: Public>(x: &mut T, v: &mut dyn Hidden) {
    x.records(v);
}

impl Holds for Frame {
    fn hidden(&mut self, v: &mut dyn Hidden) {
        match self {
            Frame::Engine(f) => f.hidden(v),
            Frame::Card(f) => f.hidden(v),
        }
    }
}

/// The engine's frames (`turn.rs`). Every variant and every step is matched by its fields, so a
/// new one does not compile until it is declared here. A step that names a card is planned and
/// not run yet; the steps a hook plans run before the next decision unless the hook planned a
/// decision ahead of them or one of them opens a window that asks. A gain can wait below a
/// decision when an effect plans more than one step.
impl Holds for EngineFrame {
    fn hidden(&mut self, v: &mut dyn Hidden) {
        match self {
            EngineFrame::Idle
            | EngineFrame::StartTurn
            | EngineFrame::Cleanup
            | EngineFrame::EndTurn
            | EngineFrame::UseAction
            | EngineFrame::CleanupDiscard
            | EngineFrame::Leaving(Leaving { player: _ })
            | EngineFrame::DiscardRest
            | EngineFrame::SetPhase(_)
            | EngineFrame::PlayAll(_)
            | EngineFrame::WhichFirst(WhichFirst { group: _ })
            | EngineFrame::MayAct(MayAct { card: _, act: _ })
            | EngineFrame::Marks(_)
            | EngineFrame::Looked { player: _, n: _ }
            | EngineFrame::ActionPhase(ActionPhase { player: _ })
            | EngineFrame::Treasures(Treasures { player: _ })
            | EngineFrame::Buys(Buys { player: _ })
            | EngineFrame::Night(NightPhase { player: _ }) => {}
            EngineFrame::ChooseWay(ChooseWay { me, instead: _, follow: _, lasts: _ })
            | EngineFrame::Playing { me, follow: _, lasts: _ }
            | EngineFrame::Resolved { me, plays_left: _, repeats_last: _ }
            | EngineFrame::NextPlay { me, plays_left: _, repeats_last: _ } => public(me, v),
            // A bought card, Event or Project is public (Dominion2nd p.5).
            EngineFrame::Pay(_) | EngineFrame::Event { player: _, index: _ } => {}
            // `used` marks the hand sources that resolved and stay in hand; the only one setup
            // accepts, Moat, shows itself as it resolves. A window about a moved card follows a gain, a trash or
            // a discard of one card, which every player sees, or a discard of several cards at
            // once, of which the other player sees the top one.
            EngineFrame::Window(Window { when, player: _, about, used: _, used_landscapes: _ }) => match about {
                About::Moved(m) if m.by.is_unseen() => v.discarded(m.by.player(), *when, &mut m.card),
                About::Play(r) => v.record(r),
                // A card played where it lies is a Supply pile's top card, which every player sees.
                About::Moved(_) | About::InPlace(_) | About::Nothing => {}
            },
            EngineFrame::WindowEach { when, player: _, card: _, n: _, more: _ } => {
                if *when == When::Discard {
                    v.unreached("the card of a discard window")
                }
            }
            EngineFrame::Fire(source) => match source {
                Source::Card(_) => v.unreached("a fired source's card"),
                // The card a gain or trash moved: public.
                Source::Moved(_) => {}
                Source::Landscape(_)
                | Source::Held(_)
                | Source::Pending(_)
                | Source::Group(_)
                | Source::PossessedTrash => {}
            },
            EngineFrame::Deliver { outcome: Outcome { moved: _, card, by: _, play }, shown } => {
                public(play, v);
                if card.is_some() && !*shown {
                    v.unreached("a delivered outcome's card");
                }
            }
            EngineFrame::Step(st) => step_holds(st, v),
        }
    }
}

fn step_holds(st: &mut Step, v: &mut dyn Hidden) {
    match st {
        Step::Counter(_)
        | Step::Draw { player: _, left: _, kind: _ }
        | Step::Look { player: _, n: _ }
        | Step::RevealHand { player: _ }
        | Step::RevealTop { player: _, n: _ }
        | Step::RevealInPlace { player: _, n: _ }
        | Step::TopToHand { player: _ }
        | Step::RevealDiscard { player: _ }
        | Step::LookDiscard { player: _ }
        | Step::DiscardFromDeck { player: _, i: _ }
        | Step::TrashFromDeck { player: _, i: _ }
        | Step::DiscardTop { player: _, n: _ }
        | Step::TrashTop { player: _, n: _ }
        | Step::DiscardFromTop { player: _, positions: _ }
        | Step::TrashHand { player: _ }
        | Step::PutBack { player: _ }
        | Step::SwapLooked { player: _ }
        | Step::DiscardSelected { from: _ }
        | Step::TrashSelected { from: _ }
        | Step::DiscardShown { from: _ }
        | Step::DiscardAside { player: _, only: _ }
        | Step::ShuffleAsideIntoDeck { player: _ }
        | Step::ShuffleIntoDeck { from: _ }
        | Step::PilesToHand { player: _ }
        | Step::DeckToDiscard { player: _ }
        | Step::ExtraTurn { player: _, kind: _ }
        | Step::ReturnToAction { player: _ }
        | Step::SetFlag(_)
        | Step::CleanupDraw(_)
        | Step::ReceiveBoon { player: _, held: _ }
        | Step::TurnBoon
        | Step::SpendBoon { player: _, boon: _, received: _ }
        | Step::DiscardBoon(_)
        | Step::TopToVillage { player: _ }
        | Step::VillageToHand { player: _ }
        | Step::ReceiveHex { player: _, hex: _ }
        | Step::DiscardHex(_)
        | Step::TakeState { player: _, state: _ }
        | Step::ReturnState { player: _, state: _ }
        | Step::TakeArtifact { player: _, artifact: _ }
        | Step::TopToWaiting { player: _, group: _ }
        | Step::SetAsideSelected { from: _, group: _ }
        | Step::ReturnGroup { group: _ }
        | Step::StrandGroup { group: _ } => {}
        Step::Replay { target, by, lasts: _ } => {
            public(target, v);
            if let Some(b) = by {
                v.record(b);
            }
        }
        Step::PlayAside { me, card: _ } | Step::MoveThis { me, to: _ } | Step::HexOthers(me) => public(me, v),
        // A gain takes a pile's card, which every player sees (Dominion2nd p.8).
        Step::Gain { player: _, card: _, to: _, own: _, bought: _ } => {}
        // A bought card is public.
        Step::PayCost { card: _ } => {}
        // The card came from play, which every player sees.
        Step::ReturnDiscarded { player: _, card: _ } => {}
        // The trash is face up.
        Step::GainFromTrash { player: _, card: _, to: _ } => {}
        // The card is the window's, declared there.
        Step::TakeMoved { to: _ } | Step::PlayMoved | Step::RevealMoved => {}
        // Every player was shown the card where it lies.
        Step::ShownToHand { player: _, card: _, n: _ } => {}
        Step::Unaffected { player: _, attack } => v.record(attack),
        Step::Reveal { player: _, card: _ }
        | Step::Trash { player: _, card: _, from: _, unheard: _ }
        | Step::Discard { player: _, card: _, from: _ }
        | Step::Topdeck { player: _, card: _ }
        | Step::RevealTopdeck { player: _, card: _ }
        | Step::DiscardToDeck { player: _, card: _ }
        | Step::DiscardToDeckShown { player: _, card: _, n: _ }
        | Step::DiscardToHand { player: _, card: _, shown: _ }
        | Step::SetAside { player: _, card: _ }
        | Step::HandToTavern { player: _, card: _ }
        | Step::AsideToHand { player: _, card: _ }
        | Step::AsideToDeck { player: _, card: _, shown: _ }
        | Step::PlaceKnown { player: _, card: _, at: _, end: _ }
        | Step::ToMat { player: _, card: _, mat: _ }
        | Step::SetAsideDown { player: _, card: _, to: _ }
        | Step::Return { card: _, group: _ }
        | Step::Inherit { player: _, card: _ } => v.unreached("a planned step's card"),
        Step::Play { owner: _, card: _, from: _, by, times: _, repeats_last: _ } => {
            v.unreached("a planned step's card");
            if let Some(b) = by {
                v.record(b);
            }
        }
        Step::PlaySupply { card: _, me } => {
            v.unreached("a planned step's card");
            public(me, v);
        }
    }
}

/// After an answer: the frame is done, or it stays to be asked again: for another pick of a set
/// (G3), or after one Debt was paid off (`offers_debt`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Answered {
    Done,
    Stays,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Asking {
    pub(crate) subject: Player,
    pub(crate) kind: DecisionKind,
}

/// Legal picks of a set in progress (G3): one kind per decision, never below the last pick, so
/// each set has one sequence. A set must reach its effective minimum, the smallest of `min`,
/// `max` and the cards in the source that `allows` admits. Below `max`, a kind is offered only
/// when the admitted cards not yet picked at or above it, itself included, can still bring the
/// set to the smaller of `min` and the admitted cards (`need` below); Stop is offered once the
/// set holds that.
///
/// For `min <= max`, `need` is the effective minimum: no sequence closes a set below it, and
/// every set of admitted cards whose size lies between it and `max` is reached by exactly one
/// sequence. A `min` above `max` is a spec no card has. `need` still reads `min`, so Stop is
/// never offered and the set closes at `max`, short of `min`, and only the sets of `max` cards
/// whose every pick leaves `need` cards in reach are reached; the measuring self-check counts
/// each such close as short. The tests `a_minimum_above_the_maximum_closes_the_set_at_the_maximum`
/// and `the_legal_lists_reach_each_set_of_allowed_size_once` pin both ranges.
///
/// With `need` 0 because no admitted card is in the source, the list is `[Stop]`, not empty, so
/// the decision can come back to the caller (the test `no_admitted_card_leaves_only_stop`).
pub(crate) fn pick_legal<C, P: Selects<C>>(p: &P, s: &State, out: &mut Legal) {
    let spec = p.set(s);
    let selected = s.zones.selected(p.subject());
    let picked = selected.total();
    let floor = selected.iter().last().map_or(Slot::FIRST, |(k, _)| k);
    let mut left = [0u16; crate::state::MAX_KINDS];
    let (mut below, mut above) = (0u16, 0u16);
    for k in s.kinds.slots().filter(|&k| p.allows(s, k)) {
        let n = s.zones.count(spec.from, k).saturating_sub(selected.get(k)) as u16;
        if k < floor {
            below += n;
        } else {
            left[k.index()] = n;
            above += n;
        }
    }
    let need = (spec.min as u16).min(picked + below + above);
    if picked >= need {
        out.push(Choice::Stop);
    }
    if picked < spec.max as u16 {
        for k in s.kinds.slots().filter(|&k| k >= floor && left[k.index()] > 0) {
            if picked + above < need {
                break;
            }
            out.push(Choice::Card(s.id(k)));
            above -= left[k.index()];
        }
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

    /// A decision's own answers, then the token moves allowed now: a Villagers, a Coffers, paying
    /// off Debt. A decision with no answer of its own still ends (or completes its pick) without
    /// asking, so a token never turns an effect with nothing to choose into a decision.
    fn legal(&self, s: &State, out: &mut Legal) {
        match self {
            Frame::Engine(f) => f.legal(s, out),
            Frame::Card(f) => f.legal(s, out),
        }
        if out.is_empty() {
            return;
        }
        let Some(a) = self.asking(s) else { return };
        if matches!(self, Frame::Engine(EngineFrame::ActionPhase(_))) && s.tokens[a.subject.index()].villagers > 0 {
            out.push(Choice::SPEND_VILLAGER);
        }
        if offers_coffers(s, a.subject) {
            out.push(Choice::SPEND_COFFERS);
        }
        if offers_debt(s, a.subject) {
            out.push(Choice::PAY_DEBT);
        }
    }

    fn answer(self, s: &mut State, steps: &mut Steps, c: Choice) -> Result<Answered, Illegal> {
        let asking = self.asking(s);
        if asking.is_some_and(|a| c.is_token_move(a.kind)) {
            let mut legal = Legal::EMPTY;
            self.legal(s, &mut legal);
            if !legal.contains(c) {
                return Err(Illegal::NotOffered(c));
            }
            match c {
                Choice::SPEND_COFFERS => spend_coffers(s),
                Choice::SPEND_VILLAGER => spend_villager(s),
                _ => pay_off_debt(s),
            }
            return Ok(Answered::Stays);
        }
        match self {
            Frame::Engine(f) => f.answer(s, steps, c),
            Frame::Card(f) => {
                let done = f.answer(s, steps, c)?;
                if let (Some(a), Choice::Mode(mode)) = (asking, c) {
                    let by = s.actor(a.subject);
                    s.answers.note(s.stack.as_slice(), f.card_id(), by, mode);
                }
                Ok(done)
            }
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
            Ok(Answered::Stays) => self.stack.push(top),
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
    /// legal choice and `Rules::auto_single`, the engine answers it and nothing records it (G7),
    /// unless the turn before this one returned no decision (`Turn::return_first`); otherwise
    /// the frame goes back on top and the loop returns. Every turn asks the Action decision, so
    /// the loop returns within two turns however many choices are forced. An empty stack starts
    /// the next turn. After each frame, the steps it planned go on the stack in written order.
    ///
    /// A step whose next frame below is an `after` continuation pushes `Deliver(outcome)` under
    /// the windows the step opens, so the outcome reaches its continuation after those windows
    /// and no other step can replace it (B10).
    pub(crate) fn run(&mut self, chance: &mut dyn Chance) {
        self.run_with(chance, &mut Steps::new());
    }

    /// `run` with a `Steps` that each pass of the loop empties, so one serves the whole run.
    pub(in crate::kernel) fn run_with(&mut self, chance: &mut dyn Chance, steps: &mut Steps) {
        #[cfg(test)]
        let mut passes = 0u32;
        loop {
            #[cfg(test)]
            {
                passes += 1;
                assert!(
                    passes <= TEST_PASSES,
                    "the run loop made {TEST_PASSES} passes without a decision: it never returns"
                );
            }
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
                    &[only] if self.rules.auto_single && !self.turn.return_first => {
                        if steps.measure.is_some() {
                            if let Some(a) = top.asking(self) {
                                let d = Decision { actor: self.actor(a.subject), subject: a.subject, kind: a.kind };
                                let (turn, number, play) = (self.turn.kind, self.turn.number, self.deciding_play());
                                let player = self.turn.player;
                                let card = self.named(only);
                                let plays = self.turn.played.total();
                                steps.auto.push(Auto {
                                    decision: d,
                                    choice: only,
                                    turn,
                                    number,
                                    player,
                                    play,
                                    card,
                                    plays,
                                });
                            }
                        }
                        let answered = top.answer(self, steps, only).expect("the only legal choice is accepted");
                        if answered == Answered::Stays {
                            self.stack.push(top);
                        }
                    }
                    _ => {
                        self.stack.push(top);
                        self.turn.returned = true;
                        self.turn.return_first = false;
                        return;
                    }
                }
            }
            steps.flush(self);
        }
    }

    /// The play whose card asks the decision on top of the stack: the nearest `Resolved` below it, or
    /// the nearest `NextPlay` for a play again by a Royal Carriage, which has no `Resolved` and runs
    /// inside the window of the play it repeats (`Step::Replay`).
    pub(crate) fn deciding_play(&self) -> Option<Me> {
        self.stack.as_slice().iter().rev().find_map(|f| match *f {
            Frame::Engine(EngineFrame::Resolved { me, .. } | EngineFrame::NextPlay { me, .. }) => Some(me),
            _ => None,
        })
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

/// Builds `DecisionKind` for a card pause at `step` in its card's frame list, or right after it
/// (`turn::MayAct`).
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

    /// A measuring `Steps` counts a set that closed below its effective minimum and no other; a
    /// plain one does not compute the minimum at all.
    #[test]
    fn a_set_closed_below_its_minimum_is_counted_when_measuring() {
        let mut steps = Steps::measuring();
        steps.closed_set(2, || 2);
        steps.closed_set(3, || 2);
        assert_eq!(steps.measured().map(|m| m.short_sets), Some(0));
        steps.closed_set(1, || 2);
        assert_eq!(steps.measured().map(|m| m.short_sets), Some(1));
        Steps::new().closed_set(0, || unreachable!("not measuring"));
    }
}

/// G3 as a property over random sets: the real `pick_legal` and `apply_pick` driven through a
/// pause with a random source, minimum, maximum and `allows` filter. It is never planned, so it
/// never becomes a `CardFrame`.
#[cfg(test)]
mod set_picks {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use super::*;
    use crate::card::{pick_answer, Hook, Selection, Spent};
    use crate::cards::Cellar;
    use crate::chance::Rng;
    use crate::decision::SetSpec;
    use crate::selfcheck::kit::{Game, P0};
    use crate::zones::Loc;

    thread_local! {
        /// The size of the selection `take` last received, or `None` before it was called.
        static TAKEN: Cell<Option<u8>> = const { Cell::new(None) };
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct Spec {
        from: Loc,
        min: u8,
        max: u8,
        /// Bit `k` admits slot `k`.
        allows: u64,
    }

    impl From<Spec> for CardFrame {
        fn from(_: Spec) -> CardFrame {
            unreachable!("the property drives the pick functions directly")
        }
    }

    impl Selects<Cellar> for Spec {
        fn subject(&self) -> Player {
            P0
        }

        fn set(&self, _s: &State) -> SetSpec {
            SetSpec { from: self.from, min: self.min, max: self.max }
        }

        fn allows(&self, _s: &State, card: Slot) -> bool {
            self.allows >> card.index() & 1 == 1
        }

        fn take(self, h: Hook<'_, Cellar>, sel: Selection) -> Spent {
            TAKEN.with(|t| t.set(Some(sel.len())));
            h.plan().discard_selected(sel)
        }
    }

    /// The selection as counts per slot: the key of a set.
    fn key(s: &State) -> Vec<u8> {
        s.kinds.slots().map(|k| s.zones.selected(P0).get(k)).collect()
    }

    /// Walks every sequence the legal lists allow from `s`, counting the sequences that close
    /// each set. At each decision Stop must be offered exactly when the set holds `need`.
    fn walk(p: &Spec, s: State, need: u16, sets: &mut BTreeMap<Vec<u8>, u32>, decisions: &mut u64) {
        let mut legal = Legal::EMPTY;
        pick_legal::<Cellar, Spec>(p, &s, &mut legal);
        let picked = s.zones.selected(P0).total();
        if legal.is_empty() {
            *sets.entry(key(&s)).or_default() += 1;
            return;
        }
        *decisions += 1;
        assert_eq!(legal.contains(Choice::Stop), picked >= need, "{p:?} picked {picked} need {need}");
        for &c in legal.as_slice() {
            let mut next = s;
            if apply_pick::<Cellar, Spec>(p, &mut next, c).expect("an offered pick is accepted") {
                *sets.entry(key(&next)).or_default() += 1;
            } else {
                walk(p, next, need, sets, decisions);
            }
        }
    }

    /// Every multiset of the admitted cards in the source whose size lies in `need..=max`.
    fn expected(source: &[u8], p: &Spec, need: u16) -> Vec<Vec<u8>> {
        let mut all = vec![Vec::new()];
        for (k, &n) in source.iter().enumerate() {
            let top = if p.allows >> k & 1 == 1 { n } else { 0 };
            all =
                all.into_iter().flat_map(|v: Vec<u8>| (0..=top).map(move |i| [v.as_slice(), &[i]].concat())).collect();
        }
        let size = |v: &Vec<u8>| v.iter().map(|&n| n as u16).sum::<u16>();
        all.into_iter().filter(|v| (need..=p.max as u16).contains(&size(v))).collect()
    }

    /// The sets reachable through the legal lists are exactly the multisets of admitted cards
    /// whose size lies between the effective minimum (the smaller of `min` and the admitted
    /// cards in the source) and `max`, each reached by one sequence.
    #[test]
    fn the_legal_lists_reach_each_set_of_allowed_size_once() {
        let piles = ["Village", "Smithy", "Cellar"];
        let mut rng = Rng::new(20261216);
        let (mut sets, mut decisions, mut short_sources) = (0usize, 0u64, 0u32);
        const TRIALS: u32 = 3000;
        for _ in 0..TRIALS {
            let mut g = Game::new(&piles);
            let kinds = g.s.kinds.slots().count() as u32;
            let cards: Vec<_> = (0..rng.below(9))
                .map(|_| g.s.id(Slot::all().nth(rng.below(kinds) as usize).expect("a slot")))
                .collect();
            let in_hand = rng.below(2) == 0;
            let (hand, discard) = if in_hand { (&cards[..], &[][..]) } else { (&[][..], &cards[..]) };
            g.arrange(P0, hand, &[], &[], discard);
            let min = rng.below(6) as u8;
            let p = Spec {
                from: if in_hand { Loc::Hand(P0) } else { Loc::Discard(P0) },
                min,
                max: min + rng.below(5) as u8,
                allows: rng.next_u64(),
            };
            let source: Vec<u8> = g.s.kinds.slots().map(|k| g.s.zones.count(p.from, k)).collect();
            let admitted: u16 =
                source.iter().enumerate().filter(|&(k, _)| p.allows >> k & 1 == 1).map(|(_, &n)| n as u16).sum();
            let need = (min as u16).min(admitted);
            short_sources += (need < min as u16) as u32;
            let mut reached = BTreeMap::new();
            walk(&p, g.s, need, &mut reached, &mut decisions);
            assert!(reached.values().all(|&n| n == 1), "{p:?}: a set reached twice: {reached:?}");
            let mut want = expected(&source, &p, need);
            want.sort();
            assert_eq!(reached.keys().cloned().collect::<Vec<_>>(), want, "{p:?} source {source:?}");
            sets += want.len();
        }
        println!("set picks: trials={TRIALS} sets={sets} decisions={decisions} sources_below_min={short_sources}");
    }

    /// What walking every legal sequence through `pick_answer` closed: each set with the number
    /// of sequences that reached it, and the decisions, Stops offered and short closes met.
    #[derive(Default)]
    struct Closed {
        sets: BTreeMap<Vec<u8>, u32>,
        decisions: u64,
        stops: u64,
        short: u64,
    }

    /// Walks every sequence the legal lists allow, answering each pick through `pick_answer`,
    /// the path a card frame takes. A closed set must have called `take` once with every card
    /// marked, and a set left open must not have called it. A state with no legal pick is
    /// closed by any answer, as `apply_pick` does.
    fn answer_walk(p: &Spec, s: State, out: &mut Closed) {
        let mut legal = Legal::EMPTY;
        pick_legal::<Cellar, Spec>(p, &s, &mut legal);
        out.decisions += !legal.is_empty() as u64;
        out.stops += legal.contains(Choice::Stop) as u64;
        let choices = if legal.is_empty() { vec![Choice::Stop] } else { legal.as_slice().to_vec() };
        for c in choices {
            let mut next = s;
            let mut steps = Steps::measuring();
            TAKEN.with(|t| t.set(None));
            match pick_answer::<Cellar, Spec>(*p, &mut next, &mut steps, c).expect("an offered pick is accepted") {
                Answered::Stays => {
                    assert_eq!(TAKEN.with(Cell::get), None, "{p:?}: take ran before the set closed");
                    answer_walk(p, next, out);
                }
                Answered::Done => {
                    let marked = key(&next);
                    let total: u8 = marked.iter().sum();
                    assert_eq!(TAKEN.with(Cell::get), Some(total), "{p:?}: take got the whole selection once");
                    out.short += steps.measured().expect("measuring").short_sets as u64;
                    *out.sets.entry(marked).or_default() += 1;
                }
            }
        }
    }

    /// A hand of the given cards in a game of the three-pile kingdom.
    fn hand_of(cards: &[CardId]) -> (Game, Spec) {
        let mut g = Game::new(&["Village", "Smithy", "Cellar"]);
        g.arrange(P0, cards, &[], &[], &[]);
        (g, Spec { from: Loc::Hand(P0), min: 0, max: 0, allows: u64::MAX })
    }

    /// A `min` above `max` is not a spec any card has. The pick closes at `max`, Stop is never
    /// offered, and the self-check's measurement counts every such close as short of `min`. Of
    /// the sets of two cards from Copper, Estate and two Smithies, the pick reaches those where
    /// each pick leaves `min` cards in reach, and not the two Smithies.
    #[test]
    fn a_minimum_above_the_maximum_closes_the_set_at_the_maximum() {
        use crate::ids::id;
        let (g, p) = hand_of(&[id::COPPER, id::ESTATE, id::SMITHY, id::SMITHY]);
        let p = Spec { min: 3, max: 2, ..p };
        let mut out = Closed::default();
        answer_walk(&p, g.s, &mut out);
        let (copper, estate, smithy) =
            (g.slot(id::COPPER).index(), g.slot(id::ESTATE).index(), g.slot(id::SMITHY).index());
        let set = |at: [usize; 2]| {
            let mut v = vec![0u8; g.s.kinds.slots().count()];
            at.iter().for_each(|&i| v[i] += 1);
            v
        };
        let mut want = vec![set([copper, estate]), set([copper, smithy]), set([estate, smithy])];
        want.sort();
        let got: Vec<_> = out.sets.keys().cloned().collect();
        assert_eq!(got, want, "the two Smithies are never reached: after one, 3 cards are out of reach");
        assert!(out.sets.values().all(|&n| n == 1), "one sequence each: {:?}", out.sets);
        assert_eq!(out.stops, 0, "Stop is never offered below the minimum");
        assert_eq!(out.short, 3, "each of the three sequences closed short of `min`");
    }

    /// The close of a set short of its minimum goes through `pick_answer`, which counts it when
    /// measuring. A minimum of two and a maximum of one: the pick closes after one card, one
    /// short of the minimum, with two cards in the source. A plain `Steps` counts nothing.
    #[test]
    fn a_set_closed_short_of_a_minimum_of_two_is_counted_by_the_pick() {
        use crate::ids::id;
        let (g, p) = hand_of(&[id::COPPER, id::ESTATE]);
        let p = Spec { min: 2, max: 1, ..p };
        let copper = Choice::Card(id::COPPER);
        for (mut steps, counted) in [(Steps::measuring(), Some(1)), (Steps::new(), None)] {
            let mut s = g.s;
            assert_eq!(pick_answer::<Cellar, Spec>(p, &mut s, &mut steps, copper), Ok(Answered::Done));
            assert_eq!(steps.measured().map(|m| m.short_sets), counted);
            assert_eq!(TAKEN.with(Cell::get), Some(1));
        }
    }

    /// With a minimum of one and no admitted card in the source the list is `[Stop]`, where it
    /// used to be empty and closed silently, so the decision can come back to the caller. No
    /// base-set card reaches it. A pick of a card is refused and Stop closes the set with no
    /// card, not short, since the effective minimum is 0.
    #[test]
    fn no_admitted_card_leaves_only_stop() {
        use crate::ids::id;
        let (g, p) = hand_of(&[id::COPPER, id::ESTATE]);
        let none = Spec { min: 1, max: 2, allows: 0, ..p };
        let empty = {
            let (g, p) = hand_of(&[]);
            (g, Spec { min: 1, max: 2, ..p })
        };
        for (s, p) in [(g.s, none), (empty.0.s, empty.1)] {
            let mut legal = Legal::EMPTY;
            pick_legal::<Cellar, Spec>(&p, &s, &mut legal);
            assert_eq!(legal.as_slice(), [Choice::Stop], "{p:?}");
            let mut closed = s;
            let mut steps = Steps::measuring();
            TAKEN.with(|t| t.set(None));
            assert_eq!(pick_answer::<Cellar, Spec>(p, &mut closed, &mut steps, Choice::Stop), Ok(Answered::Done));
            assert_eq!((TAKEN.with(Cell::get), steps.measured().map(|m| m.short_sets)), (Some(0), Some(0)));
            let mut steps = Steps::new();
            let pick = Choice::Card(id::COPPER);
            assert_eq!(
                pick_answer::<Cellar, Spec>(p, &mut s.clone(), &mut steps, pick),
                Err(Illegal::NotOffered(pick))
            );
        }
    }

    /// The multisets of `source` cards, admitted by `allows`, of exactly `size` cards in which
    /// each pick, taken in kind order, still has `need` cards in reach: the picks so far plus
    /// the admitted cards of its kind and every higher kind not yet picked.
    fn each_pick_in_reach(source: &[u8], allows: u64, size: u16, need: u16) -> Vec<Vec<u8>> {
        let admitted = |k: usize| if allows >> k & 1 == 1 { source[k] as u16 } else { 0 };
        let mut all = vec![Vec::new()];
        for k in 0..source.len() {
            all = all
                .into_iter()
                .flat_map(|v: Vec<u8>| (0..=admitted(k) as u8).map(move |i| [v.as_slice(), &[i]].concat()))
                .collect();
        }
        all.retain(|set| {
            let mut picked = 0u16;
            set.iter().enumerate().all(|(k, &n)| {
                (0..n as u16).all(|i| {
                    let above: u16 = (k..source.len()).map(admitted).sum::<u16>() - i;
                    let offered = picked + above >= need;
                    picked += 1;
                    offered
                })
            }) && picked == size
        });
        all
    }

    /// Every source of up to four cards over three kinds, in the hand and in the discard pile,
    /// with every `min` and `max` from 0 to 4 and every subset of the kinds `allows` admits,
    /// driven through `pick_legal`, `apply_pick` and `pick_answer`, against plain enumeration.
    /// The effective minimum is the smallest of `min`, `max` and the admitted cards. When `min`
    /// does not exceed `max` the reachable sets are the admitted multisets of that size up to
    /// `max`, each by one sequence, and nothing closes short. When it does, every set has `max`
    /// cards (or all the admitted ones), closes short, and is one of those each pick of which
    /// leaves `min` cards in reach.
    #[test]
    fn exhaustive_small_sources_reach_the_enumerated_sets() {
        use crate::ids::id;
        let kinds = [id::COPPER, id::ESTATE, id::SMITHY];
        let at: Vec<usize> = {
            let g = Game::new(&["Village", "Smithy", "Cellar"]);
            kinds.iter().map(|&c| g.slot(c).index()).collect()
        };
        let (mut cases, mut sources, mut above, mut sets, mut decisions) = (0u32, 0u32, 0u32, 0u64, 0u64);
        for counts in (0..5u8).flat_map(|a| (0..5u8).flat_map(move |b| (0..5u8).map(move |c| [a, b, c]))) {
            if counts.iter().sum::<u8>() > 4 {
                continue;
            }
            for in_hand in [true, false] {
                let cards: Vec<CardId> =
                    counts.iter().zip(kinds).flat_map(|(&n, c)| std::iter::repeat_n(c, n as usize)).collect();
                let mut g = Game::new(&["Village", "Smithy", "Cellar"]);
                let (hand, discard) = if in_hand { (&cards[..], &[][..]) } else { (&[][..], &cards[..]) };
                g.arrange(P0, hand, &[], &[], discard);
                let from = if in_hand { Loc::Hand(P0) } else { Loc::Discard(P0) };
                let source: Vec<u8> = g.s.kinds.slots().map(|k| g.s.zones.count(from, k)).collect();
                sources += 1;
                for (min, max, subset) in
                    (0..5u8).flat_map(|a| (0..5u8).flat_map(move |b| (0..8u32).map(move |m| (a, b, m))))
                {
                    let allows = (0..3).filter(|j| subset >> j & 1 == 1).fold(0u64, |m, j| m | 1 << at[j]);
                    let p = Spec { from, min, max, allows };
                    let admitted: u16 = (0..3).filter(|j| subset >> j & 1 == 1).map(|j| counts[j] as u16).sum();
                    let need = (min as u16).min(admitted);
                    let effective = need.min(max as u16);
                    let mut out = Closed::default();
                    answer_walk(&p, g.s, &mut out);
                    let mut reached = BTreeMap::new();
                    walk(&p, g.s, need, &mut reached, &mut 0);
                    assert_eq!(reached, out.sets, "{p:?}: the two walks close the same sets the same way");
                    assert!(out.sets.values().all(|&n| n == 1), "{p:?} source {source:?}: a set reached twice");
                    let mut want = if need <= max as u16 {
                        expected(&source, &p, effective)
                    } else {
                        each_pick_in_reach(&source, allows, max as u16, need)
                    };
                    want.sort();
                    assert_eq!(out.sets.keys().cloned().collect::<Vec<_>>(), want, "{p:?} source {source:?}");
                    let sequences: u64 = out.sets.values().map(|&n| n as u64).sum();
                    assert_eq!(out.short, if need > max as u16 { sequences } else { 0 }, "{p:?}: short closes");
                    cases += 1;
                    above += (min > max) as u32;
                    sets += want.len() as u64;
                    decisions += out.decisions;
                }
            }
        }
        println!("exhaustive set picks: sources={sources} cases={cases} min_above_max={above} sets={sets} decisions={decisions}");
    }
}

/// The run loop's paths that no card the loop runs takes yet: a set pick, a card's own
/// decision, and an `after` frame receiving its step's outcome. Cellar and Vassal exercise them
/// in games built without setup's check; this tests the loop, not those cards.
#[cfg(test)]
mod paths {
    use super::*;
    use crate::decision::Asker;
    use crate::ids::id;
    use crate::selfcheck::Capped;
    use crate::setup::Kingdom;
    use crate::state::Rules;
    use crate::turn::{ActionPhase, GainTo, Phase, When};
    use crate::zones::Move;

    const P0: Player = Player::P0;

    fn game(cards: &[CardId], hand: &[(CardId, u8)]) -> (State, Capped) {
        let mut k = Kingdom::EMPTY;
        for &c in cards {
            k.add_pile(c, cards.len()).expect("room");
        }
        let mut rng = Capped::test(21);
        let mut s = k.build(Rules::default(), &mut rng).expect("built");
        let slot = |s: &State, c: CardId| s.slot_of(c).expect("in the game");
        for k in s.kinds.slots() {
            while s.count(Loc::Hand(P0), k) > 0 {
                s.zones.apply(&s.kinds, P0, P0, Move::Trash(k, Loc::Hand(P0)), &mut rng);
            }
        }
        for &(c, n) in hand {
            for _ in 0..n {
                let k = slot(&s, c);
                s.zones.apply(&s.kinds, P0, P0, Move::Gain(k, GainTo::Hand), &mut rng);
            }
        }
        s.stack.pop();
        s.turn.phase = Phase::Action;
        s.stack.push(Frame::Engine(EngineFrame::ActionPhase(ActionPhase { player: P0 })));
        s.run(&mut rng);
        (s, rng)
    }

    fn kind(s: &State) -> (Asker, u8) {
        let d = s.decision().expect("a decision");
        (d.kind.asker, d.kind.step)
    }

    /// G3: a set is picked one kind per decision, never below the previous pick, with Stop once
    /// the minimum is met; a pick below the floor is refused and changes nothing; the set
    /// completes when no pick is left and reaches `take` once, whose bulk discard clears the
    /// selection.
    #[test]
    fn a_set_pick_runs_one_kind_per_decision_in_non_decreasing_order() {
        let (mut s, mut rng) = game(&[id::CELLAR], &[(id::CELLAR, 1), (id::COPPER, 2), (id::ESTATE, 2)]);
        s.step(Choice::Card(id::CELLAR), &mut rng).expect("play Cellar");
        assert_eq!(kind(&s), (Asker::Card(id::CELLAR), 0));
        assert_eq!(s.legal().as_slice(), [Choice::Stop, Choice::Card(id::COPPER), Choice::Card(id::ESTATE)]);
        s.step(Choice::Card(id::ESTATE), &mut rng).expect("one Estate");
        assert_eq!(s.legal().as_slice(), [Choice::Stop, Choice::Card(id::ESTATE)], "nothing below the last pick");
        let before = s;
        let below = Choice::Card(id::COPPER);
        assert_eq!(s.clone().step(below, &mut rng.clone()), Err(Illegal::NotOffered(below)));
        assert_eq!(s, before);
        let discard = s.size(Loc::Discard(P0));
        s.step(Choice::Card(id::ESTATE), &mut rng).expect("the other Estate");
        assert_eq!(s.size(Loc::Discard(P0)), discard + 2, "no pick left: the set completed");
        assert_eq!(s.count(Loc::Discard(P0), s.slot_of(id::ESTATE).expect("in the game")), 2);
        assert_eq!(s.size(Loc::Hand(P0)), 2 + 2, "two Coppers and two cards drawn");
        assert_eq!(s.zones.selected(P0).total(), 0, "the bulk discard took the selection");
    }

    /// B10: Vassal's discard from the deck hands the card it moved to the `after` frame below
    /// it, which asks a card's own decision; the answer plays the card from the discard pile.
    #[test]
    fn an_after_frame_receives_the_outcome_of_the_step_above_it() {
        let (mut s, mut rng) = game(&[id::VASSAL, id::VILLAGE], &[(id::VASSAL, 1), (id::COPPER, 4)]);
        let village = s.slot_of(id::VILLAGE).expect("in the game");
        s.zones.apply(&s.kinds, P0, P0, Move::Gain(village, GainTo::DeckTop), &mut rng);
        s.step(Choice::Card(id::VASSAL), &mut rng).expect("play Vassal");
        assert_eq!(kind(&s), (Asker::Card(id::VASSAL), 1), "Flipped got the Village and asks");
        assert_eq!(s.legal().as_slice(), [Choice::Stop, Choice::Card(id::VILLAGE)]);
        assert_eq!(s.turn.coins, 2);
        s.step(Choice::Card(id::VILLAGE), &mut rng).expect("play the Village");
        assert_eq!(s.count(Loc::InPlay(P0), village), 1);
        assert_eq!(s.count(Loc::Discard(P0), village), 0);
        assert_eq!(s.turn.actions, 2, "the Village played by Vassal used no Action");
        assert_eq!(s.played_this_turn(village), 1);
    }

    /// Deferred effects enter the pending table in the order they were registered (the third
    /// review of pull request 13, KERNEL UNIT INPUT 5).
    #[test]
    fn deferred_effects_enter_the_table_in_registration_order() {
        let (mut s, _) = game(&[], &[]);
        let mut steps = Steps::new();
        steps.defer_this_turn(Player::P1, When::StartOfTurn, Policy::NEXT_START, None);
        steps.defer_this_turn(P0, When::StartOfTurn, Policy::NEXT_START, None);
        steps.flush(&mut s);
        let players: Vec<Player> = s.pending.entries().iter().map(|e| e.player).collect();
        assert_eq!(players, [Player::P1, P0]);
    }
}
