//! The card author's API.
//!
//! A card is one file, `cards/<expansion>/<slug>.rs`, named after its `data/cards` entry. It has:
//! - a unit struct implementing `Behavior` (its id and its hooks, as `const` function pointers);
//! - one struct per place its effect can pause, each implementing `Decide`, `Then`, `Selects`,
//!   or `Victim`;
//! - one `frames!` line listing those structs.
//!
//! The order of effects (G1). A hook never changes the game. It receives a `Hook`: read access
//! to the state as it is when the hook starts. To act, it turns the `Hook` into a `Plan` and
//! appends steps. Every operation is a step, counters included: draw, discard, reveal, look,
//! gain, trash, play, set aside, +Actions, +Buys, +Coins, asks. When the hook returns, the
//! engine runs the steps in the order they were written, each to completion with every window
//! it opens, before the next one starts. `Hook::plan` consumes the `Hook`, so after the first
//! step a hook has no way to read the state: reading the result of its own earlier step does
//! not compile. A later read goes through a continuation (`Plan::then`, `Plan::ask`), which
//! receives a fresh `Hook` after the earlier steps resolved.

use crate::decision::{Decide, Selects, Then};
use crate::frame::{Frame, Steps};
use crate::ids::{CardId, Player, Slot};
use crate::state::State;
use crate::turn::{Counter, EngineFrame, ExtraTurn, GainTo, Step, When};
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
/// or a Reaction without `TRIGGERS` fails to compile.
pub(crate) trait Behavior {
    const ID: CardId;
    /// Action, Treasure, Night: what playing it does.
    const PLAY: Option<PlayFn> = None;
    /// Treasure: whether "play all Treasures" may play it (the user's decision, 2026-12-16).
    const AUTOPLAY: Autoplay = Autoplay::Unset;
    /// The card can play another card (Throne Room, Band of Misfits, Vassal). Setup uses it to
    /// bound the stack depth (design document F4).
    const PLAYS_CARDS: bool = false;
    /// Event, Project: what buying it does.
    const BUY: Option<BuyFn> = None;
    /// Boon, Hex: what receiving it does.
    const RECEIVE: Option<ReceiveFn> = None;
    /// Victory, Curse, Landmark: points at game end.
    const SCORE: Option<ScoreFn> = None;
    /// Reactions, Reserve calls, Landmark triggers.
    const TRIGGERS: &'static [Trigger] = &[];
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
    Tavern,
    /// Landscapes in the game (Tomb).
    Table,
}

/// What a trigger receives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fired {
    pub(crate) player: Player,
    pub(crate) source: Slot,
    /// The play the trigger is about: the Attack for Moat, the resolved Action for Royal Carriage.
    pub(crate) about: Option<Me>,
}

/// One play being resolved (F1).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Me {
    pub(crate) owner: Player,
    /// The in-play card that stays in play for this play's lasting effects. The played card
    /// itself, or the Band of Misfits that played a Supply card.
    pub(crate) host: PlayRef,
    /// What "this" means in the instructions being followed.
    pub(crate) this: This,
    /// The kind whose instructions run.
    pub(crate) card: Slot,
}

/// The card "this" refers to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum This {
    /// The card in play.
    #[default]
    Unset,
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
/// for each. A card puts `EachOther<ItsVictim>` in its `frames!` list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct EachOther<V> {
    pub(crate) attacker: Me,
    pub(crate) left: u8,
    pub(crate) victim: V,
}

impl<V: Victim> Then for EachOther<V>
where
    EachOther<V>: Into<Frame>,
{
    fn resume(self, h: Hook<'_>) {
        todo!("next victim in `left` not unaffected: plan self minus that victim after victim.hit")
    }
}

/// Read access for one hook, as the state is when the hook starts.
pub(crate) struct Hook<'a> {
    s: &'a State,
    steps: &'a mut Steps,
}

impl<'a> Hook<'a> {
    pub(crate) fn new(s: &'a State, steps: &'a mut Steps) -> Hook<'a> {
        Hook { s, steps }
    }

    /// Borrowed from the `Hook`, so it cannot be used after `plan`.
    pub(crate) fn state(&self) -> &State {
        self.s
    }

    pub(crate) fn hand_size(&self, p: Player) -> u16 {
        self.s.zones.size(Loc::Hand(p))
    }

    /// Ends reading and starts writing steps.
    pub(crate) fn plan(self) -> Plan<'a> {
        Plan { steps: self.steps }
    }
}

/// The steps of one hook, run in the order written. Each method appends one step.
pub(crate) struct Plan<'a> {
    steps: &'a mut Steps,
}

impl Plan<'_> {
    fn step(&mut self, s: Step) {
        self.steps.push(Frame::Engine(EngineFrame::Step(s)));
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

    /// One step for `n` cards. It can pause in the middle: a shuffle is a point other cards can
    /// react to (G1).
    pub(crate) fn draw(&mut self, p: Player, n: u8) {
        self.step(Step::Draw { player: p, left: n });
    }

    /// Looks at the top `n` cards of `p`'s deck. They stay on the deck, known to `p`.
    pub(crate) fn look_top(&mut self, p: Player, n: u8) {
        self.step(Step::Look { player: p, n });
    }

    pub(crate) fn reveal(&mut self, p: Player, card: Slot) {
        self.step(Step::Reveal { player: p, card });
    }

    pub(crate) fn gain(&mut self, p: Player, card: Slot, to: GainTo) {
        self.step(Step::Gain { player: p, card, to });
    }

    pub(crate) fn trash(&mut self, p: Player, card: Slot, from: Loc) {
        self.step(Step::Trash { player: p, card, from });
    }

    /// The `i`-th card from the top of `p`'s deck, known to `p`, to `to`.
    pub(crate) fn move_top(&mut self, p: Player, i: u8, to: Loc) {
        self.step(Step::MoveTop { player: p, i, to });
    }

    /// Plays `card` from `from` `times` times in a row: one play each, each resolved completely
    /// before the next (Dominion2nd p.14). `by`: the card that plays it adds itself to the
    /// played card's `keeps`, so it stays in play as long as that card does (G2). A card that
    /// plays another without staying for it (Vassal) passes `None`.
    pub(crate) fn play(&mut self, owner: Player, card: Slot, from: Loc, by: Option<Me>, times: u8) {
        let by = by.map(|m| m.host);
        self.step(Step::Play { owner, card, from, by, times });
    }

    /// Plays a card that is already in play again (Royal Carriage).
    pub(crate) fn replay(&mut self, target: PlayRef, by: Me) {
        self.step(Step::Replay { target, by: by.host });
    }

    /// Band of Misfits: plays the top card of `card`'s Supply pile and leaves it there. `me`
    /// stays in play as long as the played card would have.
    pub(crate) fn play_supply(&mut self, card: Slot, me: Me) {
        self.step(Step::PlaySupply { card, me });
    }

    /// Overlord, as the Empires rulebook in sources has it (Q-0007): `me` takes on `card`'s identity while in play, then
    /// follows its instructions.
    pub(crate) fn become_card(&mut self, me: Me, card: Slot) {
        self.step(Step::Become { me, card });
    }

    /// Moves `me` from play to its owner's Tavern mat (Reserve cards).
    pub(crate) fn to_tavern(&mut self, me: Me) {
        self.step(Step::ToTavern(me));
    }

    pub(crate) fn extra_turn(&mut self, t: ExtraTurn) {
        self.step(Step::ExtraTurn(t));
    }

    /// Turns over the next Hex; each player in `victims` follows it (Dominion-Nocturne-Rules p.3).
    pub(crate) fn hex_each(&mut self, victims: u8) {
        self.step(Step::HexEach { victims });
    }

    /// Marks `p` unaffected by the current play of `attack` (Moat).
    pub(crate) fn unaffected(&mut self, p: Player, attack: Me) {
        self.step(Step::Unaffected { player: p, attack: attack.host });
    }

    /// Pauses on a decision. `D: Into<Frame>` holds only for structs listed in their card's `frames!`.
    pub(crate) fn ask<D: Decide>(&mut self, d: D) {
        self.steps.push(d.into());
    }

    /// Asks `p.subject()` for a set of cards (G3).
    pub(crate) fn pick<P: Selects>(&mut self, p: P) {
        self.steps.push(p.into());
    }

    /// Runs `t` after the steps written before it have resolved.
    pub(crate) fn then<T: Then>(&mut self, t: T) {
        self.steps.push(t.into());
    }

    /// Runs `victim.hit` for each other player not made unaffected by a reaction to this play.
    pub(crate) fn attack_others<V: Victim>(&mut self, attacker: Me, victim: V)
    where
        EachOther<V>: Into<Frame>,
    {
        let left = 1 << attacker.owner.other().0;
        self.steps.push(EachOther { attacker, left, victim }.into());
    }

    /// A Duration's later half: run `t` at the start of `me`'s owner's next turn. `me.host`
    /// stays in play until it has run. Registering is not a step: no card can react to it, and
    /// nothing can observe it before the hook returns.
    pub(crate) fn at_next_turn<T: Then>(&mut self, me: Me, t: T) {
        self.steps.defer(me, When::StartOfTurn, t.into());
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
}

/// A finished set pick. Not `Clone` or `Copy` and its fields are private to this module: it can
/// be moved into one `Plan::*_selected` method and nothing else, so it cannot be used twice.
#[must_use = "a Selection must be passed to one Plan::*_selected method"]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    from: Loc,
    count: u8,
}

impl Selection {
    pub(crate) fn len(&self) -> usize {
        self.count as usize
    }
}

/// The engine's side: the run loop makes a `Selection` when a set pick completes.
pub(crate) fn completed(from: Loc, count: u8) -> Selection {
    Selection { from, count }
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

/// Declares a card's pause structs. Generates:
/// - a reference to `Impl::<Card>`, so a card left out of the registry does not compile;
/// - `enum Frame` with one variant per struct;
/// - `impl From<Struct> for crate::frame::Frame` for each, so `Plan::ask`, `pick` and `then`
///   accept only listed structs;
/// - `impl Paused for Frame`, dispatching `ask`, `pick` and `then` entries, with
///   `DecisionKind` = (card id, position in this list).
macro_rules! frames {
    ($card:ident => enum $F:ident { $( $how:ident $V:ident($T:ty) ),* $(,)? }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum $F { $( $V($T) ),* }

        const _: $crate::cards::Impl = $crate::cards::Impl::$card;

        $(
            impl ::core::convert::From<$T> for $crate::frame::Frame {
                fn from(x: $T) -> Self {
                    $crate::frame::Frame::Card($crate::cards::CardFrame::$card($F::$V(x)))
                }
            }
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
        }
    };

    (@asking then $x:ident $step:expr, $card:ident) => { None };
    (@asking $how:ident $x:ident $step:expr, $card:ident) => {
        Some($crate::frame::Asking {
            subject: $crate::card::frames!(@subject $how $x),
            kind: $crate::frame::card_kind(<$crate::cards::$card as $crate::card::Behavior>::ID, $step),
        })
    };
    (@subject ask $x:ident) => { $crate::decision::Decide::subject(&$x) };
    (@subject pick $x:ident) => { $crate::decision::Selects::subject(&$x) };
    (@legal ask $x:ident $s:ident $out:ident) => { $crate::decision::legal_of(&$x, $s, $out) };
    (@legal pick $x:ident $s:ident $out:ident) => { $crate::frame::pick_legal(&$x, $s, $out) };
    (@legal then $x:ident $s:ident $out:ident) => { () };
    (@answer ask $x:ident $s:ident $steps:ident $c:ident) => {
        $crate::decision::answer($x, $crate::card::Hook::new(&*$s, $steps), $c).map(|()| $crate::frame::Answered::Done)
    };
    (@answer pick $x:ident $s:ident $steps:ident $c:ident) => { $crate::frame::pick_answer($x, $s, $steps, $c) };
    (@answer then $x:ident $s:ident $steps:ident $c:ident) => { Err($crate::decision::Illegal::NotOffered($c)) };
    (@proceed then $x:ident $s:ident $steps:ident) => {
        $crate::decision::Then::resume($x, $crate::card::Hook::new(&*$s, $steps))
    };
    (@proceed $how:ident $x:ident $s:ident $steps:ident) => { unreachable!("the run loop answers ask and pick frames") };
}
pub(crate) use frames;

/// The registry. `build.rs` writes the one call from the files under `cards/`. Generates `Impl`,
/// `CardFrame`, and the hook tables.
macro_rules! registry {
    ($( $Name:ident => $($seg:ident)::+ ),* $(,)?) => {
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

            pub(crate) fn plays_cards(self) -> bool {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::PLAYS_CARDS ),* }
            }

            pub(crate) fn triggers(self) -> &'static [$crate::card::Trigger] {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::TRIGGERS ),* }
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
        }
    };
}
pub(crate) use registry;

/// What a card module imports.
pub(crate) mod prelude {
    pub(crate) use crate::card::{
        frames, Behavior, EachOther, Fired, Hook, Live, Me, PlayFn, Selection, Spent, Trigger, Victim,
    };
    pub(crate) use crate::decision::{modes, Among, Decide, Selects, SetSpec, Then};
    pub(crate) use crate::ids::{id, CardId, Player, Slot, Types};
    pub(crate) use crate::state::{State, Whose};
    pub(crate) use crate::turn::{ExtraTurn, When};
    pub(crate) use crate::zones::Loc;
}
