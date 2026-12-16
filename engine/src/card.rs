//! The card author's API.
//!
//! A card is one file, `cards/<expansion>/<slug>.rs`, named after its `data/cards` entry. It has:
//! - a unit struct implementing `Behavior` (its id and its hooks, as `const` function pointers);
//! - one struct per place its effect can pause, each implementing `Decide`, `Selects`, `Then`,
//!   `After`, `Later`, or `Victim`;
//! - one `frames!` line listing those structs.
//!
//! The order of effects (G1). A hook never changes the game. It receives a `Hook`: read access
//! to the state as it is when the hook starts. To act, it turns the `Hook` into a `Plan` and
//! appends steps. Every operation is a step, counters included: draw, discard, reveal, look,
//! gain, trash, play, set aside, +Actions, +Buys, +Coins, asks. When the hook returns, the
//! engine runs the steps in the order they were written, each to completion with every window
//! it opens, before the next one starts. `Hook::plan` consumes the `Hook`, so after the first
//! step a hook has no way to read the state. A later read goes through a continuation
//! (`Plan::then`, `Plan::after`, `Plan::ask`), which receives a fresh `Hook` after the earlier
//! steps resolved.
//!
//! What the compiler does not catch: a value read from the `Hook` before `plan` and used to
//! decide a later step is the value from before the earlier steps ran. Reading "hand size after
//! drawing" that way gives the size before drawing. Card tests catch it, not the compiler.
//!
//! What card code cannot reach (B6): the constructors of `Me`, `Slot`, `PlayRef` and
//! `Selection`, the engine's own pauses, and the state's fields. They are `pub(in crate::kernel)`
//! and `cards/` is outside `kernel`.

use crate::cards::CardFrame;
use crate::decision::{After, Decide, Later, Selects, Then};
use crate::frame::{Answered, Frame, Steps};
use crate::ids::{Boon, CardId, Hex, Player, Slot, StateCard};
use crate::state::State;
use crate::turn::{Counter, EngineFrame, Flag, GainTo, Source, Step, TurnKind, When};
use crate::zones::{Loc, PlayRef};

pub(crate) type PlayFn = for<'a> fn(Hook<'a>, Me);
pub(crate) type BuyFn = for<'a> fn(Hook<'a>, Player);
pub(crate) type ReceiveFn = for<'a> fn(Hook<'a>, Player);
pub(crate) type ScoreFn = fn(&State, Player) -> i16;
pub(crate) type FireFn = for<'a> fn(Hook<'a>, Fired);

/// What a named thing does. Every hook has a default of "none".
///
/// Which hooks must be set is derived from the card's types in `data/cards`: `build.rs` emits
/// one `const` assertion per card, so an Action without `PLAY`, a Treasure without `AUTOPLAY`,
/// a Reaction without `TRIGGERS`, a Way without `WAY` or a Trait without `TRAIT` fails to
/// compile. Attack and Duration require no hook: an Attack that never calls `attack_others`, or
/// a Duration that never registers a later effect, compiles (design document, "検査の限界").
///
/// Whether a card plays other cards is not declared here: `build.rs` derives it from the card
/// file's calls to `Plan::play`, `replay`, `play_supply`, `play_aside` and `become_card` (B7).
pub(crate) trait Behavior {
    const ID: CardId;
    /// Action, Treasure, Night: what playing it does.
    const PLAY: Option<PlayFn> = None;
    /// Treasure: whether "play all Treasures" may play it (the user's decision, 2026-12-16).
    const AUTOPLAY: Autoplay = Autoplay::Unset;
    /// Event, Project: what buying it does.
    const BUY: Option<BuyFn> = None;
    /// Event: can be bought once per game by each player (Inheritance).
    const ONCE_PER_GAME: bool = false;
    /// Way: what using it instead of a card's instructions does. Receives the play's `Me`.
    const WAY: Option<PlayFn> = None;
    /// Trait: how it changes the cards of its pile.
    const TRAIT: Option<TraitRule> = None;
    /// Boon, Hex: what receiving it does.
    const RECEIVE: Option<ReceiveFn> = None;
    /// Victory, Curse: the points one copy is worth to its owner at game end.
    const SCORE: Option<ScoreFn> = None;
    /// Reactions, Reserve calls, Landmark triggers.
    const TRIGGERS: &'static [Trigger] = &[];
    /// Kinds this card brings into the game beside its own pile, in the one place setup reads
    /// (B9): an Heirloom that replaces a starting Copper, or a non-Supply pile it gains from.
    const COMPANIONS: &'static [Companion] = &[];
}

/// Whether "play all Treasures" plays this Treasure. `Unsafe` when playing it can hurt its
/// owner or needs a decision (Cursed Gold gains a Curse). Required for every Treasure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Autoplay {
    Unset,
    Safe,
    Unsafe,
}

impl Autoplay {
    pub(crate) const fn is_set(self) -> bool {
        !matches!(self, Autoplay::Unset)
    }
}

/// A Trait's effect on the cards of its pile, read by the engine where it applies.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct TraitRule {
    /// Times a play follows the card's instructions (Reckless: 2, one play, F2).
    pub(crate) follow: u8,
    /// Coins taken off the cost, never below 0 (Cheap: 1, DomPlunder p.7).
    pub(crate) cheaper: u8,
    /// At Clean-up, back to its pile instead of the discard pile (Reckless).
    pub(crate) return_from_play: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Companion {
    /// Replaces one starting Copper of each player (Dominion-Nocturne-Rules p.2).
    Heirloom(CardId),
    /// A non-Supply pile set out beside the Supply.
    Pile(CardId),
}

/// "When `when` happens, while this is in `live`, `fire` may (or must) run."
#[derive(Clone, Copy)]
pub(crate) struct Trigger {
    pub(crate) when: When,
    pub(crate) live: Live,
    pub(crate) optional: bool,
    pub(crate) fire: FireFn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Live {
    Hand,
    InPlay,
    /// On the Tavern mat. Choosing it calls the card into play first (`Step::Call`).
    Tavern,
    /// Landscapes in the game (Tomb).
    Table,
}

/// What a trigger or a pending effect receives. Built by the engine when it fires; never stored
/// in a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fired {
    /// Whose trigger: the reacting player, the trasher for Tomb.
    pub(crate) player: Player,
    pub(crate) source: Source,
    /// The play the window is about: the Attack for Moat, the resolved Action for Royal
    /// Carriage, the played card for Merchant.
    pub(crate) about: Option<Me>,
    /// The card the window's move moved, for gain, trash and discard timings (B2).
    pub(crate) moved: Option<Slot>,
    /// The called card's own play, for a Reserve card the engine called from the Tavern mat.
    pub(crate) me: Option<Me>,
}

impl Fired {
    /// The source's kind when it is a card in a zone (a Moat in hand).
    pub(crate) fn card(&self) -> Option<Slot> {
        match self.source {
            Source::Card(c) => Some(c),
            _ => None,
        }
    }
}

/// One play being resolved (F1). Made only by the engine: its fields and constructor are
/// hidden from `cards/`, so a card cannot invent a host to register itself under (B6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Me {
    pub(in crate::kernel) owner: Player,
    /// The in-play card that stays in play for this play's lasting effects. The played card
    /// itself, or the Band of Misfits that played a Supply card.
    pub(in crate::kernel) host: PlayRef,
    /// What "this" means in the instructions being followed.
    pub(in crate::kernel) this: This,
    /// The kind whose instructions run.
    pub(in crate::kernel) card: Slot,
}

impl Me {
    pub(in crate::kernel) fn new(owner: Player, host: PlayRef, this: This, card: Slot) -> Me {
        Me { owner, host, this, card }
    }

    pub(crate) fn owner(self) -> Player {
        self.owner
    }

    /// The kind whose instructions run.
    pub(crate) fn card(self) -> Slot {
        self.card
    }
}

/// The card "this" refers to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum This {
    /// The card in play.
    InPlay(PlayRef),
    /// The top card of a Supply pile, played by Band of Misfits and left there: moving "this"
    /// fails, and it is not in play (Dominion-Rules-DarkAges p.5).
    Supply(Slot),
    /// A set-aside card played by Way of the Mouse and left set aside (Dominion-Menagerie-Rules p.14).
    Aside,
}

/// One victim's part of an attack.
pub(crate) trait Victim: Copy + Eq + core::fmt::Debug {
    fn hit(self, h: Hook<'_>, attacker: Me, victim: Player);
}

/// The engine's attack loop, carrying the card's per-victim part. Visits the other players in
/// turn order from the attacker's left, skips those a reaction made unaffected, and runs `hit`
/// for each. A card puts `then Each(EachOther<ItsVictim>)` in its `frames!` list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct EachOther<V> {
    attacker: Me,
    left: u8,
    victim: V,
}

impl<V: Victim> Then for EachOther<V> {
    fn resume(self, h: Hook<'_>) {
        todo!("next victim in `left` not unaffected: plan self minus that victim after victim.hit")
    }
}

/// Read access for one hook, as the state is when the hook starts.
#[must_use = "a hook that ignores its Hook writes no steps"]
pub(crate) struct Hook<'a> {
    s: &'a State,
    steps: &'a mut Steps,
}

impl<'a> Hook<'a> {
    pub(crate) fn new(s: &'a State, steps: &'a mut Steps) -> Hook<'a> {
        Hook { s, steps }
    }

    /// Borrowed from the `Hook`, so it cannot be used after `plan`. The reads card code may
    /// make are `State`'s `pub(crate)` methods; its fields are hidden.
    pub(crate) fn state(&self) -> &State {
        self.s
    }

    pub(crate) fn hand_size(&self, p: Player) -> u16 {
        self.s.size(Loc::Hand(p))
    }

    /// Ends reading and starts writing steps.
    pub(crate) fn plan(self) -> Plan<'a> {
        Plan { steps: self.steps }
    }
}

/// The steps of one hook, run in the order written. Each method appends one step. A plan that
/// is created and dropped as a statement (`h.plan();`) fails to compile.
#[must_use = "a Plan holds the hook's steps; write them with its methods"]
pub(crate) struct Plan<'a> {
    steps: &'a mut Steps,
}

impl Plan<'_> {
    fn step(&mut self, s: Step) {
        self.steps.push(Frame::Engine(EngineFrame::Step(s)));
    }

    fn card(&mut self, f: CardFrame) {
        self.steps.push(Frame::Card(f));
    }

    /// The turn structure's own pauses. Hidden from `cards/`: a card cannot ask an
    /// engine-owned decision (B6).
    pub(in crate::kernel) fn engine(&mut self, f: EngineFrame) {
        self.steps.push(Frame::Engine(f));
    }

    pub(crate) fn add_actions(&mut self, n: u8) {
        self.step(Step::Counter(Counter::Actions(n)));
    }

    pub(crate) fn add_buys(&mut self, n: u8) {
        self.step(Step::Counter(Counter::Buys(n)));
    }

    pub(crate) fn add_coins(&mut self, n: u8) {
        self.step(Step::Counter(Counter::Coins(n)));
    }

    /// Victory tokens (Tomb). In a possessed turn they go to the possessor.
    pub(crate) fn add_vp(&mut self, p: Player, n: i8) {
        self.step(Step::Counter(Counter::VpTokens(p, n)));
    }

    // --- Moves. The verb fixes who sees the card (`zones::Move`, B1). ---------------------

    /// One step for `n` cards, seen by the owner. It can pause in the middle: a shuffle is a
    /// point other cards can react to (G1). Follow it with `after` to learn the last card drawn.
    pub(crate) fn draw(&mut self, p: Player, n: u8) {
        self.step(Step::Draw { player: p, left: n });
    }

    /// Looks at the top `n` cards of `p`'s deck. They stay on the deck, known to `p`.
    pub(crate) fn look_top(&mut self, p: Player, n: u8) {
        self.step(Step::Look { player: p, n });
    }

    /// Reveals a card in hand to both players. It stays in hand.
    pub(crate) fn reveal(&mut self, p: Player, card: Slot) {
        self.step(Step::Reveal { player: p, card });
    }

    pub(crate) fn reveal_hand(&mut self, p: Player) {
        self.step(Step::RevealHand { player: p });
    }

    /// Reveals the top `n` cards of `p`'s deck into `p`'s open set-aside group, face up.
    pub(crate) fn reveal_top(&mut self, p: Player, n: u8) {
        self.step(Step::RevealTop { player: p, n });
    }

    pub(crate) fn gain(&mut self, p: Player, card: Slot, to: GainTo) {
        self.step(Step::Gain { player: p, card, to });
    }

    pub(crate) fn trash(&mut self, p: Player, card: Slot, from: Loc) {
        self.step(Step::Trash { player: p, card, from });
    }

    pub(crate) fn discard(&mut self, p: Player, card: Slot, from: Loc) {
        self.step(Step::Discard { player: p, card, from });
    }

    /// Hand to the top of the deck, seen by the owner (by both after `reveal`).
    pub(crate) fn topdeck(&mut self, p: Player, card: Slot) {
        self.step(Step::Topdeck { player: p, card });
    }

    /// Discard pile to the top of the deck, seen by the owner.
    pub(crate) fn discard_to_deck(&mut self, p: Player, card: Slot) {
        self.step(Step::DiscardToDeck { player: p, card });
    }

    /// Hand to the open set-aside group, face up.
    pub(crate) fn set_aside(&mut self, p: Player, card: Slot) {
        self.step(Step::SetAside { player: p, card });
    }

    /// Discards the `i`-th card from the top of `p`'s deck, face up.
    pub(crate) fn discard_from_deck(&mut self, p: Player, i: u8) {
        self.step(Step::DiscardFromDeck { player: p, i });
    }

    pub(crate) fn trash_from_deck(&mut self, p: Player, i: u8) {
        self.step(Step::TrashFromDeck { player: p, i });
    }

    /// Swaps the two known cards on top of `p`'s deck.
    pub(crate) fn swap_top(&mut self, p: Player) {
        self.step(Step::SwapTop { player: p });
    }

    /// Discards `p`'s whole open set-aside group.
    pub(crate) fn discard_aside(&mut self, p: Player) {
        self.step(Step::DiscardAside { player: p });
    }

    /// Puts `p`'s whole deck into the discard pile, unseen.
    pub(crate) fn deck_to_discard(&mut self, p: Player) {
        self.step(Step::DeckToDiscard { player: p });
    }

    pub(crate) fn discard_selected(&mut self, sel: Selection) -> Spent {
        let from = sel.from;
        self.step(Step::DiscardSelected { from });
        Spent::of(sel)
    }

    pub(crate) fn trash_selected(&mut self, sel: Selection) -> Spent {
        let from = sel.from;
        self.step(Step::TrashSelected { from });
        Spent::of(sel)
    }

    // --- Plays. -----------------------------------------------------------------------------

    /// Plays `card` from `from` `times` times in a row: one play each, each resolved completely
    /// before the next (Dominion2nd p.14). `by`: the card that plays it adds itself to the
    /// played card's `keeps`, so it stays in play as long as that card does (G2). A card that
    /// plays another without staying for it (Vassal) passes `None`.
    pub(crate) fn play(&mut self, owner: Player, card: Slot, from: Loc, by: Option<Me>, times: u8) {
        let by = by.map(|m| m.host);
        self.step(Step::Play { owner, card, from, by, times });
    }

    /// A second play of `target`, which must still be in play (Royal Carriage); `by` stays for
    /// it.
    pub(crate) fn replay(&mut self, target: Me, by: Me) {
        self.step(Step::Replay { target: target.host, by: by.host });
    }

    /// Band of Misfits: plays the top card of `card`'s Supply pile and leaves it there. `me`
    /// stays in play as long as the played card would have.
    pub(crate) fn play_supply(&mut self, card: Slot, me: Me) {
        self.step(Step::PlaySupply { card, me });
    }

    /// Way of the Mouse: in place of `me`'s instructions, plays the card put aside at setup;
    /// that card does not move.
    pub(crate) fn play_aside(&mut self, me: Me) {
        self.step(Step::PlayAside { me });
    }

    /// Overlord, as the Empires rulebook in sources has it (Q-0007): `me` takes on `card`'s
    /// identity while in play, then follows its instructions.
    pub(crate) fn become_card(&mut self, me: Me, card: Slot) {
        self.step(Step::Become { me, card });
    }

    /// Moves `me` from play to its owner's Tavern mat (Reserve cards).
    pub(crate) fn to_tavern(&mut self, me: Me) {
        self.step(Step::ToTavern(me));
    }

    // --- Turn and other effects. ----------------------------------------------------------

    pub(crate) fn extra_turn(&mut self, p: Player, kind: TurnKind) {
        self.step(Step::ExtraTurn { player: p, kind });
    }

    pub(crate) fn set_flag(&mut self, f: Flag) {
        self.step(Step::SetFlag(f));
    }

    /// Cards drawn in this turn's Clean-up (Outpost: 3).
    pub(crate) fn cleanup_draw(&mut self, n: u8) {
        self.step(Step::CleanupDraw(n));
    }

    /// Druid: receives one of its set-aside Boons, which stays set aside.
    pub(crate) fn receive_druid_boon(&mut self, p: Player, boon: Boon) {
        self.step(Step::ReceiveBoon { player: p, boon, druid: true });
    }

    /// Turns over the next Hex; every other player not made unaffected by `attack` follows that
    /// one Hex (Dominion-Nocturne-Rules p.3).
    pub(crate) fn hex_others(&mut self, attack: Me) {
        self.step(Step::HexOthers { attack: attack.host });
    }

    pub(crate) fn receive_hex(&mut self, p: Player, hex: Hex) {
        self.step(Step::ReceiveHex { player: p, hex });
    }

    pub(crate) fn take_state(&mut self, p: Player, state: StateCard) {
        self.step(Step::TakeState { player: p, state });
    }

    /// Inheritance: sets the Supply card aside for the game under `p`'s Estate token.
    pub(crate) fn inherit(&mut self, p: Player, card: Slot) {
        self.step(Step::Inherit { player: p, card });
    }

    /// Marks `p` unaffected by the current play of `attack` (Moat).
    pub(crate) fn unaffected(&mut self, p: Player, attack: Me) {
        self.step(Step::Unaffected { player: p, attack: attack.host });
    }

    // --- Pauses and continuations. Each takes only structs listed in the card's `frames!`. --

    /// Pauses on a decision.
    pub(crate) fn ask<D: Decide + Into<CardFrame>>(&mut self, d: D) {
        self.card(d.into());
    }

    /// Asks `p.subject()` for a set of cards (G3).
    pub(crate) fn pick<P: Selects>(&mut self, p: P) {
        self.card(p.into());
    }

    /// Runs `t` after the steps written before it have resolved.
    pub(crate) fn then<T: Then + Into<CardFrame>>(&mut self, t: T) {
        self.card(t.into());
    }

    /// Runs `a` with what the step written just before it did (B10).
    pub(crate) fn after<A: After + Into<CardFrame>>(&mut self, a: A) {
        self.card(a.into());
    }

    /// Runs `victim.hit` for each other player not made unaffected by a reaction to this play.
    pub(crate) fn attack_others<V: Victim>(&mut self, attacker: Me, victim: V)
    where
        EachOther<V>: Into<CardFrame>,
    {
        let left = 1 << attacker.owner.other().0;
        self.card(EachOther { attacker, left, victim }.into());
    }

    /// A Duration's later half: run `t` at the start of `me`'s owner's next turn. `me.host`
    /// stays in play until it has run. Registering is not a step: no card can react to it, and
    /// nothing can observe it before the hook returns.
    pub(crate) fn at_next_turn<L: Later + Into<CardFrame>>(&mut self, me: Me, t: L) {
        self.steps.defer(me.owner, Some(me.host), When::StartOfTurn, true, t.into());
    }

    /// A delayed effect for the rest of this turn, with no card kept in play: run `t` each time
    /// `when` happens and `t.wants` it (Merchant). It expires at Clean-up.
    pub(crate) fn this_turn<L: Later + Into<CardFrame>>(&mut self, owner: Player, when: When, t: L) {
        self.steps.defer(owner, None, when, false, t.into());
    }
}

/// A finished set pick. Not `Clone` or `Copy`, and only the engine's `pick_answer` (in this
/// module) can make one: it can be moved into one `Plan::*_selected` method and nothing else,
/// so it cannot be used twice or forged.
#[must_use = "a Selection must be passed to one Plan::*_selected method"]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    from: Loc,
    count: u8,
}

impl Selection {
    pub(crate) fn len(&self) -> u8 {
        self.count
    }
}

/// Proof that a `Selection` was consumed. Only the `*_selected` methods make one.
#[derive(Debug)]
pub(crate) struct Spent(());

impl Spent {
    fn of(sel: Selection) -> Spent {
        let Selection { .. } = sel;
        Spent(())
    }
}

/// Applies one pick of a set. A kind marks one card and the frame stays; Stop, reaching `max`,
/// or running out of candidates completes the set and calls `take` once with the selection.
/// Here, beside `Selection`, because it is the only place a `Selection` is made (A2).
pub(crate) fn pick_answer<P: Selects>(
    p: P,
    s: &mut State,
    steps: &mut Steps,
    c: crate::decision::Choice,
) -> Result<Answered, crate::decision::Illegal> {
    let spec = p.set(s);
    if !crate::frame::apply_pick(&p, s, c)? {
        return Ok(Answered::MorePicks);
    }
    let count = s.selected_count(p.subject());
    let _spent = p.take(Hook::new(&*s, steps), Selection { from: spec.from, count });
    Ok(Answered::Done)
}

/// Declares a card's pause structs. Generates:
/// - a reference to `Impl::<Card>`, so a card left out of the registry does not compile;
/// - `enum Frame` with one variant per struct;
/// - `impl From<Struct> for CardFrame` for each, so `Plan::ask`, `pick`, `then`, `after` and the
///   deferrals accept only listed structs;
/// - `impl Paused for Frame`, dispatching each entry by its tag (`ask`, `pick`, `then`,
///   `after`, `later`), with `DecisionKind` = (card id, position in this list);
/// - for each `later` struct, a check that it holds at most one byte (B4).
macro_rules! frames {
    ($card:ident => enum $F:ident { $( $how:ident $V:ident($T:ty) ),* $(,)? }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum $F { $( $V($T) ),* }

        const _: $crate::cards::Impl = $crate::cards::Impl::$card;

        $(
            impl ::core::convert::From<$T> for $crate::cards::CardFrame {
                fn from(x: $T) -> Self {
                    $crate::cards::CardFrame::$card($F::$V(x))
                }
            }
            $crate::card::frames!(@size $how $T);
        )*

        impl $F {
            #[allow(unused_mut, unused_assignments, unreachable_code)]
            fn step_index(&self) -> u8 {
                let mut i = 0u8;
                $(
                    if matches!(self, $F::$V(_)) { return i; }
                    i += 1;
                )*
                unreachable!()
            }
        }

        impl $crate::frame::Paused for $F {
            fn asking(&self, s: &$crate::state::State) -> Option<$crate::frame::Asking> {
                match *self {
                    $( $F::$V(x) => $crate::card::frames!(@asking $how x (self.step_index()), $card), )*
                }
            }

            fn legal(&self, s: &$crate::state::State, out: &mut $crate::decision::Legal) {
                match *self {
                    $( $F::$V(x) => $crate::card::frames!(@legal $how x s out), )*
                }
            }

            fn answer(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                c: $crate::decision::Choice,
            ) -> Result<$crate::frame::Answered, $crate::decision::Illegal> {
                match self {
                    $( $F::$V(x) => $crate::card::frames!(@answer $how x s steps c), )*
                }
            }

            fn proceed(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                _chance: &mut dyn $crate::chance::Chance,
            ) {
                match self {
                    $( $F::$V(x) => $crate::card::frames!(@proceed $how x s steps), )*
                }
            }

            fn deliver(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, d: $crate::frame::Delivery) {
                match self {
                    $( $F::$V(x) => $crate::card::frames!(@deliver $how x s steps d), )*
                }
            }
        }
    };

    (@size later $T:ty) => {
        const _: () = assert!(::core::mem::size_of::<$T>() <= 1, "a `later` frame holds at most its owner");
    };
    (@size $how:ident $T:ty) => {};
    (@asking ask $x:ident $step:expr, $card:ident) => {
        Some($crate::frame::Asking {
            subject: $crate::decision::Decide::subject(&$x),
            kind: $crate::frame::card_kind(<$crate::cards::$card as $crate::card::Behavior>::ID, $step),
        })
    };
    (@asking pick $x:ident $step:expr, $card:ident) => {
        Some($crate::frame::Asking {
            subject: $crate::decision::Selects::subject(&$x),
            kind: $crate::frame::card_kind(<$crate::cards::$card as $crate::card::Behavior>::ID, $step),
        })
    };
    (@asking $how:ident $x:ident $step:expr, $card:ident) => { None };
    (@legal ask $x:ident $s:ident $out:ident) => { $crate::decision::legal_of(&$x, $s, $out) };
    (@legal pick $x:ident $s:ident $out:ident) => { $crate::frame::pick_legal(&$x, $s, $out) };
    (@legal $how:ident $x:ident $s:ident $out:ident) => { () };
    (@answer ask $x:ident $s:ident $steps:ident $c:ident) => {
        $crate::decision::answer($x, $crate::card::Hook::new(&*$s, $steps), $c).map(|()| $crate::frame::Answered::Done)
    };
    (@answer pick $x:ident $s:ident $steps:ident $c:ident) => { $crate::card::pick_answer($x, $s, $steps, $c) };
    (@answer $how:ident $x:ident $s:ident $steps:ident $c:ident) => { Err($crate::decision::Illegal::NotOffered($c)) };
    (@proceed then $x:ident $s:ident $steps:ident) => {
        $crate::decision::Then::resume($x, $crate::card::Hook::new(&*$s, $steps))
    };
    (@proceed $how:ident $x:ident $s:ident $steps:ident) => {
        unreachable!("ask and pick frames are answered; after and later frames are delivered to")
    };
    (@deliver after $x:ident $s:ident $steps:ident $d:ident) => {
        $crate::decision::After::resume($x, $crate::card::Hook::new($s, $steps), $d.outcome())
    };
    (@deliver later $x:ident $s:ident $steps:ident $d:ident) => {
        $crate::decision::Later::resume($x, $crate::card::Hook::new($s, $steps), $d.fired())
    };
    (@deliver $how:ident $x:ident $s:ident $steps:ident $d:ident) => {
        unreachable!("only after and later frames receive a delivery")
    };
}
pub(crate) use frames;

/// The registry. `build.rs` writes the one call from the files under `cards/`. Generates `Impl`,
/// `CardFrame`, and the hook tables.
macro_rules! registry {
    ($( $Name:ident => $($seg:ident)::+ [plays_cards: $plays:literal] ),* $(,)?) => {
        /// Every implemented card, landscape, and component.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum Impl { $( $Name ),* }

        $( pub(crate) use $($seg)::+ :: $Name; )*

        /// One variant per implemented card, holding that card's pause enum.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum CardFrame { $( $Name($($seg)::+ :: Frame) ),* }

        impl Impl {
            pub(crate) fn of(id: $crate::ids::CardId) -> Option<Impl> {
                $( if id == <$Name as $crate::card::Behavior>::ID { return Some(Impl::$Name); } )*
                None
            }

            pub(crate) fn play(self) -> Option<$crate::card::PlayFn> {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::PLAY ),* }
            }

            pub(crate) fn autoplay(self) -> $crate::card::Autoplay {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::AUTOPLAY ),* }
            }

            /// Derived by `build.rs` from the card file's calls (B7), never declared by hand.
            pub(crate) fn plays_cards(self) -> bool {
                match self { $( Impl::$Name => $plays ),* }
            }

            pub(crate) fn triggers(self) -> &'static [$crate::card::Trigger] {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::TRIGGERS ),* }
            }

            pub(crate) fn companions(self) -> &'static [$crate::card::Companion] {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::COMPANIONS ),* }
            }
        }

        impl $crate::frame::Paused for CardFrame {
            fn asking(&self, s: &$crate::state::State) -> Option<$crate::frame::Asking> {
                match self { $( CardFrame::$Name(f) => f.asking(s) ),* }
            }
            fn legal(&self, s: &$crate::state::State, out: &mut $crate::decision::Legal) {
                match self { $( CardFrame::$Name(f) => f.legal(s, out) ),* }
            }
            fn answer(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                c: $crate::decision::Choice,
            ) -> Result<$crate::frame::Answered, $crate::decision::Illegal> {
                match self { $( CardFrame::$Name(f) => f.answer(s, steps, c) ),* }
            }
            fn proceed(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                chance: &mut dyn $crate::chance::Chance,
            ) {
                match self { $( CardFrame::$Name(f) => f.proceed(s, steps, chance) ),* }
            }
            fn deliver(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, d: $crate::frame::Delivery) {
                match self { $( CardFrame::$Name(f) => f.deliver(s, steps, d) ),* }
            }
        }
    };
}
pub(crate) use registry;

/// What a card module imports.
pub(crate) mod prelude {
    pub(crate) use crate::card::{
        frames, Autoplay, Behavior, BuyFn, Companion, EachOther, Fired, Hook, Live, Me, PlayFn, ScoreFn, Selection,
        Spent, TraitRule, Trigger, Victim,
    };
    pub(crate) use crate::decision::{modes, After, Among, Decide, Later, Selects, SetSpec, Then};
    pub(crate) use crate::ids::{id, Boon, CardId, Cost, Player, Slot, Types};
    pub(crate) use crate::state::{State, Whose};
    pub(crate) use crate::turn::{Flag, GainTo, Outcome, Phase, TurnKind, When};
    pub(crate) use crate::zones::Loc;
}
