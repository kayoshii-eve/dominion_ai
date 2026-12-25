//! The card author's API.
//!
//! A card is one file, `cards/<expansion>/<slug>.rs`, named after its `data/cards` entry. It has:
//! - a unit struct implementing `Behavior` (its id and its hooks, as `const` function pointers);
//! - one struct per place its effect can pause, each implementing `Decide`, `Selects`, `Then`,
//!   `After`, `Later`, or `Victim` for that card;
//! - one `frames!` line listing those structs.
//!
//! The order of effects (G1). A hook never changes the game. It receives a `Hook`: read access
//! to the state as it is when the hook starts. To act, it turns the `Hook` into a `Plan` and
//! appends steps. Every operation is a step, counters included: draw, discard, reveal, look,
//! gain, trash, play, set aside, +Actions, +Buys, +Coins, asks. When the hook returns, the
//! engine runs the steps in the order they were written, each to completion with every window
//! it opens, before the next one starts. `Hook::plan` consumes the `Hook`, so after the first
//! step a hook has no way to read the state. A later read goes through a continuation
//! (`Plan::then`, `Did::after`, `Plan::ask`), which receives a fresh `Hook` after the earlier
//! steps resolved.
//!
//! The brand. `Hook<'_, C>` and `Plan<'_, C>` carry the card `C` they belong to, and the pause
//! traits take it as a parameter (`impl Decide<ThroneRoom> for Choose`). A hook of one card
//! cannot be passed to another card's hook, a card cannot plan another card's pauses or the
//! engine's, and the steps that play a card exist only on `Plan<'_, C>` where `C: PlaysCards`,
//! the marker the card declares and the registry reads.
//!
//! What the compiler does not catch: a value read from the `Hook` before `plan` and used to
//! decide a later step is the value from before the earlier steps ran. Reading "hand size after
//! drawing" that way gives the size before drawing. Card tests catch it, not the compiler.
//!
//! What card code cannot reach (B6): the constructors of `Me`, `Slot`, `Player`, `CardId`,
//! `PlayRef`, `AttackId`, `PlayId`, `Selection` and `Steps`, the engine's own pauses, and the
//! state's fields. They are `pub(in crate::kernel)` and `cards/` is outside `kernel`. This guards
//! against mistakes. It is not a proof against an author who sets out to break it: card files
//! are in the same crate, so a `pub(crate)` item is theirs to call (design document, "検査の限界").

use core::marker::PhantomData;

use crate::decision::{After, Decide, Later, Selects, Then};
use crate::frame::{Answered, Frame, Steps};
use crate::ids::{Artifact, Boon, CardId, Held, Player, Slot, StateCard, Types};
use crate::state::{GroupEffect, Policy, State};
use crate::turn::{Act, Counter, Drawing, EngineFrame, Flag, GainTo, MayAct, Source, Step, TakeTo, TurnKind, When};
use crate::zones::{Group, Loc, PlayRef};

pub(crate) type PlayFn<C> = for<'a> fn(Hook<'a, C>, Me);
pub(crate) type BuyFn<C> = for<'a> fn(Hook<'a, C>, Player);
pub(crate) type GroupFn<C> = for<'a> fn(Hook<'a, C>, Group);
pub(crate) type ReceiveFn<C> = for<'a> fn(Hook<'a, C>, Player);
pub(crate) type ScoreFn = fn(&State, Player) -> i16;
pub(crate) type FireFn<C> = for<'a> fn(Hook<'a, C>, Fired);
pub(crate) type WantsFn = fn(&State, &Fired) -> bool;

/// What a named thing does. Every hook has a default of "none".
///
/// Which hooks must be set is derived from the card's types in `data/cards`: `build.rs` emits
/// one `const` assertion per card, so an Action without `PLAY`, a Treasure without `AUTOPLAY`,
/// a Reaction without `TRIGGERS`, a Way without `WAY` or a Trait without `TRAIT` fails to
/// compile. Attack and Duration require no hook: an Attack that never calls `attack_others`, or
/// a Duration that never registers a later effect, compiles (design document, "検査の限界").
pub(crate) trait Behavior: Sized + 'static {
    const ID: CardId;
    /// Action, Treasure, Night: what playing it does.
    const PLAY: Option<PlayFn<Self>> = None;
    /// Treasure: whether "play all Treasures" may play it (the user's decision, 2026-12-16).
    const AUTOPLAY: Autoplay = Autoplay::Unset;
    /// A card whose play keeps a group of set-aside cards (`Plan::keep_group`): what it does at
    /// the start of each of the owner's next turns, while the group holds a card.
    const GROUP: Option<GroupFn<Self>> = None;
    /// Event: what buying it does. A Project does nothing at once: buying it puts the player's cube
    /// on it (`turn::buy_landscape`), and `TRIGGERS` that are `Live::Owned` do the rest.
    const BUY: Option<BuyFn<Self>> = None;
    /// A Supply card that can be paid for in another way than its cost (Animal Fair).
    const PRICE: Option<Price<Self>> = None;
    /// Event: can be bought once per game by each player (Inheritance).
    const ONCE_PER_GAME: bool = false;
    /// Event: can be bought once in each turn (Desperation).
    const ONCE_PER_TURN: bool = false;
    /// Where the card is gained when the effect that gains it names no place, a purchase too (Den of
    /// Sin). In a possessed turn the possessor gains it there.
    const GAINED_TO: GainTo = GainTo::Discard;
    /// Way: what using it instead of a card's instructions does. Receives the play's `Me`.
    const WAY: Option<PlayFn<Self>> = None;
    /// Trait: how it changes the cards of its pile.
    const TRAIT: Option<TraitRule> = None;
    /// Boon, Hex: what receiving it does.
    const RECEIVE: Option<ReceiveFn<Self>> = None;
    /// Boon: after it is received it stays in front of its receiver until that turn's Clean-up,
    /// instead of going to the Boon discard pile (Dominion-Nocturne-Rules p.3). A Boon received
    /// through Druid stays with Druid either way (p.6).
    const KEEP_UNTIL_CLEANUP: bool = false;
    /// Victory, Curse: the points one copy is worth to its owner at game end. State: the points
    /// to a player who holds it, counted once per player (Miserable). Landmark: the points it
    /// gives or takes from each player at game end, counted once per player (Wall).
    const SCORE: Option<ScoreFn> = None;
    /// Victory: `SCORE` counts only the copies on their owner's Tavern mat (Distant Lands).
    const SCORES_ON_MAT: bool = false;
    /// Reactions, Reserve calls, Landmark triggers, the start-of-Buy-phase rule of a State.
    const TRIGGERS: &'static [Trigger<Self>] = &[];
    /// Whether an event concerns the card's triggers in a zone; none: every event at their timing
    /// does (Royal Carriage: only an Action still in play). Read for a landscape too (Sewers: only
    /// while its owner has a card in hand), and for the moved card's own (Treasury); not for `Held`.
    const WANTS: Option<WantsFn> = None;
    /// Kinds this card brings into the game beside its own pile, in the one place setup reads
    /// (B9): an Heirloom that replaces a starting Copper, or a non-Supply pile it gains from.
    const COMPANIONS: &'static [Companion] = &[];
}

/// Another way to pay for the card when it is bought: it costs what it costs, and one Buy either way.
/// `can`: whether the player could pay so now, with whatever coins; the card is then offered. `pay` runs
/// in place of the payment, once the Buy is used, and before the gain with all it sets off: it asks
/// for the way, if `State::affords` says that there are two, and plans it (`Plan::pay_cost` is the
/// cost). It has no other user. What forbids a purchase is no price and stands where a purchase is
/// offered (`BuyAnswer::each`): Debt, Deluded, and later the bar of Grand Market and Flourishing Trade.
pub(crate) struct Price<C> {
    pub(crate) can: fn(&State, Player) -> bool,
    pub(crate) pay: BuyFn<C>,
}

/// Declared by a card whose hooks play cards (Throne Room, Vassal, Band of Misfits). The steps
/// that play a card are methods of `Plan<'_, C>` only where `C: PlaysCards`, so a card that
/// plays one without the declaration does not compile, and the registry reads the declaration
/// (`Impl::plays_cards`) for setup's bounds. A declaration on a card that never plays one only
/// makes the bound larger.
pub(crate) trait PlaysCards {}

/// Reads whether `C` declares `PlaysCards`, for the registry. The two traits below give a
/// method of one name; method lookup takes the first, which needs the declaration, before the
/// second, which needs one more reference.
pub(crate) struct Probe<C>(PhantomData<fn() -> C>);

impl<C> Probe<C> {
    pub(crate) const NEW: Probe<C> = Probe(PhantomData);
}

pub(crate) trait Declared {
    fn plays_cards(&self) -> bool {
        true
    }
}

impl<C: PlaysCards> Declared for Probe<C> {}

pub(crate) trait Undeclared {
    fn plays_cards(&self) -> bool {
        false
    }
}

impl<C> Undeclared for &Probe<C> {}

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
    /// Times a play follows the card's instructions (Reckless: 2, one play, F2). A Way used in
    /// place of the instructions is followed once: the extra pass repeats the card's own
    /// instructions only (DomPlunder p.8).
    pub(crate) follow: u8,
    /// Coins taken off the cost, never below 0 (Cheap: 1, DomPlunder p.7).
    pub(crate) cheaper: u8,
    /// Discarded from play, it goes back to its pile (Reckless, DomPlunder p.8), after what hears the
    /// discard and unless that took it.
    pub(crate) return_from_play: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Companion {
    /// Replaces one starting Copper of each player (Dominion-Nocturne-Rules p.2).
    Heirloom(CardId),
    /// A non-Supply pile set out beside the Supply.
    Pile(CardId),
    /// An Artifact the card gives; nobody holds it at first. It is no kind.
    Artifact(Artifact),
}

impl Companion {
    pub(crate) fn card(self) -> CardId {
        match self {
            Companion::Heirloom(c) | Companion::Pile(c) => c,
            Companion::Artifact(a) => a.card(),
        }
    }

    /// The kind it adds to the game, if it is a card.
    pub(crate) fn kind(self) -> Option<CardId> {
        match self {
            Companion::Heirloom(c) | Companion::Pile(c) => Some(c),
            Companion::Artifact(_) => None,
        }
    }
}

/// "When `when` happens, while this is in `live`, `fire` may (or must) run."
pub(crate) struct Trigger<C> {
    pub(crate) when: When,
    pub(crate) live: Live,
    pub(crate) optional: bool,
    pub(crate) fire: FireFn<C>,
}

impl<C> Trigger<C> {
    pub(crate) const fn spec(&self) -> TriggerSpec {
        TriggerSpec { when: self.when, live: self.live, optional: self.optional }
    }
}

/// A trigger without its hook, as a window lists it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TriggerSpec {
    pub(crate) when: When,
    pub(crate) live: Live,
    pub(crate) optional: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Live {
    /// In hand, and it stays there (Moat).
    Hand,
    /// In hand. Choosing it discards it, before its hook's steps (Beggar, Market Square), so each
    /// copy can be chosen in one window.
    HandDiscard,
    /// The card the window's move moved: gained, trashed or discarded itself, and wherever it is by the time
    /// it acts. The window's player is the one it acts for: who gained it, or was told to trash
    /// it.
    Moved,
    #[expect(
        dead_code,
        reason = "no card declares a trigger that is live while it is in play yet; a later card unit will"
    )]
    /// In play, whether it would stay there or not. Its hook takes a copy out of play, so each copy
    /// can be chosen in one window (`When::CleanupStart`: Walled Village, Alchemist).
    InPlay,
    /// On the Tavern mat. Choosing it calls the card into play first (`turn::fire`).
    Tavern,
    /// On the Tavern mat. Choosing it discards it from there, which is no call, before its hook's
    /// steps, so each copy can be chosen in one window (Wine Merchant).
    TavernDiscard,
    /// The pile of the card is in the game: a rule for every player, whoever has the card, and with the
    /// pile empty (Shaman; at a gain, Footpad). Not of a card set aside for Way of the Mouse, which has
    /// no pile (Q-0133). It acts once in a window.
    Pile,
    /// Landscapes in the game, for both players (Tomb; an Ally, whose `WANTS` asks for a Favor to
    /// spend, and a Prophecy, whose `WANTS` asks whether it has come true, when those run).
    Table,
    /// A Project, for a player who has a cube on it (Barracks, Sewers). A start-of-turn trigger
    /// of one bought this turn first acts at its owner's next turn: this turn's window is over.
    Owned,
    /// A State or an Artifact, for the player who holds it (Deluded, Envious, Key).
    Held(Held),
}

impl Live {
    /// What offers it is still there once its trigger was chosen, so a window marks
    /// its kind used (`Window::used`). From every other place of a player's cards it leaves first.
    pub(crate) fn stays(self) -> bool {
        matches!(self, Live::Hand) || self == Live::Pile
    }
}

/// What a trigger or a pending effect receives. Built by the engine when it fires; never stored
/// in a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Fired {
    /// Whose trigger: the reacting player, the trasher for Tomb, the player who registered a
    /// pending effect.
    pub(crate) player: Player,
    /// Whose event it is: who gained, trashed, discarded or played the card, or whose turn starts.
    /// Another player than `player` only for a listener that hears the others (Swamp Hag).
    pub(crate) subject: Player,
    pub(crate) source: Source,
    /// `AttackPlayed`: the Attack the reaction answers. Only `Plan::unaffected` takes it, so a
    /// reaction cannot pin, move or replay the attacker's card.
    pub(crate) attack: Option<AttackId>,
    /// `Played`, `ActionResolved`: the play the window is about (Merchant's Silver, the Action
    /// Royal Carriage replays). `None` in an `AttackPlayed` window.
    pub(crate) play: Option<PlayId>,
    /// The card the window's move moved, for gain, trash and discard timings (B2).
    pub(crate) moved: Option<Slot>,
    /// `Gain`: the player who gained the card bought it (Haggler, Hoard).
    pub(crate) bought: bool,
    /// The moved card still lies where the move put it, so an effect of this window can take it
    /// (`Plan::take_moved`). What moves it wants this (`Behavior::WANTS`): the second of two such
    /// effects finds it gone.
    pub(crate) lies: bool,
    /// It lies among the cards of a possessed player trashed in this turn, which come back as the turn
    /// ends: the return and an effect that takes the card are of one time, so the possessor picks
    /// (Fortress).
    pub(crate) set_aside: bool,
    /// The card in play the hook is of. For a Reserve card the engine called from the Tavern mat, its
    /// own record, not a play (calling is not playing). For a pending effect, the card whose play
    /// registered this copy with its `me`: `None` once it, or the card that repeated the play, has left
    /// play, and for an effect registered for a player and not for a card (`this_turn`, `each_time`).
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

/// The play an `AttackPlayed` window answers. Made only by the engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AttackId {
    pub(in crate::kernel) host: PlayRef,
}

/// A play, by owner and kind: the one a window is about (`Fired::play`), or the one a step of this
/// card made (`Outcome::play`). Made only by the engine. `Plan::replay` plays its card again and
/// `Plan::trash_played` trashes it. It outlives the card's stay in play: a frame may hold it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayId {
    pub(in crate::kernel) owner: Player,
    pub(in crate::kernel) card: Slot,
    pub(in crate::kernel) at: PlayAt,
}

/// Where a play stands. A record's handle finds nothing once its card has left play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::kernel) enum PlayAt {
    /// The window about it is open, and its card is in play.
    InPlay(PlayRef),
    /// The window about it is open, and its card has left play.
    Gone(PlayRef),
    /// It is over with every repeat and every window of its own, whether its card is in play or not.
    Over(PlayRef),
    /// The play of a card where it lies (a Supply card Band of Misfits plays): no record names it.
    InPlace,
}

impl PlayId {
    pub(crate) fn owner(self) -> Player {
        self.owner
    }

    pub(crate) fn card(self) -> Slot {
        self.card
    }

    /// In a window about the play: whether the played card is in play, where this play put it or
    /// found it.
    pub(crate) fn in_play(self) -> bool {
        matches!(self.at, PlayAt::InPlay(_))
    }

    pub(in crate::kernel) fn host(self) -> Option<PlayRef> {
        match self.at {
            PlayAt::InPlay(r) | PlayAt::Gone(r) | PlayAt::Over(r) => Some(r),
            PlayAt::InPlace => None,
        }
    }
}

/// One play being resolved (F1). Made only by the engine: its fields and constructor are
/// hidden from `cards/`, so a card cannot invent a host to register itself under (B6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Me {
    pub(in crate::kernel) owner: Player,
    /// The in-play card that stays in play for this play: the played card itself, or the Band
    /// of Misfits that played a Supply card. Under the current wording a Band of Misfits plays
    /// no Duration card (the supplied page on the February 2025 errata), so it never hosts a
    /// pending effect. Nor does it keep a Duration card that a Supply Throne Room
    /// it played plays from hand: it leaves play at that turn's Clean-up (Q-0020, answered by the
    /// user; `Plan::play`). A Reaction to an Attack is marked on
    /// the play (`Me::spares`), not on the card: the card can leave play before the Attack is done.
    pub(in crate::kernel) host: PlayRef,
    /// The record of the card in play that repeats this play: what the play sets up for a later turn is
    /// lost when that card is not in play as the turn ends. `host`'s own index when no card repeats it. An
    /// index alone, for the room in a frame: no card leaves play between the start of a play and what it
    /// sets up.
    by: u8,
    /// What "this" is, and whether the play leaves the other player unaffected, in one byte: a play
    /// is in the largest frames (`FRAME_MAX`).
    stand: u8,
    /// The kind whose instructions run: the played kind, the Supply card a Band of Misfits
    /// follows, or the set-aside card an Estate or the Way plays.
    pub(in crate::kernel) card: Slot,
}

impl Me {
    pub(in crate::kernel) fn new(owner: Player, host: PlayRef, this: This, card: Slot) -> Me {
        Me { owner, host, by: host.ix() as u8, stand: this as u8, card }
    }

    /// The same play, as one that the card of `by` repeats, or no card in play.
    pub(in crate::kernel) fn repeated_by(self, by: Option<PlayRef>) -> Me {
        Me { by: by.unwrap_or(self.host).ix() as u8, ..self }
    }

    /// `card` played where it lies, as the instructions of this play.
    pub(in crate::kernel) fn follows(self, this: This, card: Slot) -> Me {
        Me { by: self.by, ..Me::new(self.owner, self.host, this, card) }
    }

    /// The records that what this play sets up for a later turn hangs on: its own card's, and the index of the
    /// one that repeats it, or its own again.
    pub(in crate::kernel) fn hangs_on(self) -> (PlayRef, u8) {
        (self.host, self.by)
    }

    /// Both handles, for `Hidden`.
    pub(in crate::kernel) fn handles(&mut self) -> (&mut PlayRef, &mut u8) {
        (&mut self.host, &mut self.by)
    }

    /// What "this" means in the instructions being followed.
    pub(crate) fn this(self) -> This {
        match self.stand & !Me::SPARES {
            0 => This::InPlay,
            1 => This::Gone,
            2 => This::Supply,
            _ => This::Aside,
        }
    }

    pub(crate) fn owner(self) -> Player {
        self.owner
    }

    /// The kind whose instructions run.
    pub(crate) fn card(self) -> Slot {
        self.card
    }

    /// The in-play card "this" is: `None` for a card played where it lies.
    pub(crate) fn in_play(self) -> Option<PlayRef> {
        match self.this() {
            This::InPlay => Some(self.host),
            This::Gone | This::Supply | This::Aside => None,
        }
    }

    /// The record the played card had or has: `None` for a card played where it lies.
    pub(in crate::kernel) fn record(self) -> Option<PlayRef> {
        match self.this() {
            This::InPlay | This::Gone => Some(self.host),
            This::Supply | This::Aside => None,
        }
    }

    const SPARES: u8 = 1 << 2;

    /// Whether this play of an Attack leaves `p` unaffected (Moat, Lighthouse).
    pub(in crate::kernel) fn spares(self, p: Player) -> bool {
        self.stand & Me::SPARES != 0 && p == self.owner.other()
    }

    /// The other player is unaffected by this play, wherever its card goes. Every play, also of a card
    /// played again, starts without it.
    pub(in crate::kernel) fn spare_the_other(&mut self) {
        self.stand |= Me::SPARES;
    }
}

/// The card "this" refers to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum This {
    /// The card in play: `Me::host`.
    InPlay,
    /// The card had left play before this play of it began (a Mining Village trashed in its first
    /// play by a Throne Room, a Specialist's Horse): moving "this" fails, and `Me::host` finds
    /// nothing.
    Gone,
    /// A Supply pile's top card, of kind `Me::card`, that Band of Misfits plays and leaves in the
    /// pile: moving "this" fails, and it is not in play (Dominion-Rules-DarkAges p.5).
    Supply,
    /// A set-aside card played by Way of the Mouse and left set aside: moving "this" fails, and
    /// it is not in play (Dominion-Menagerie-Rules p.14).
    Aside,
}

/// One victim's part of an attack, for card `C`.
pub(crate) trait Victim<C>: Copy + Eq + core::fmt::Debug {
    fn hit(self, h: Hook<'_, C>, attacker: Me, victim: Player);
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

impl<C, V: Victim<C>> Then<C> for EachOther<V>
where
    EachOther<V>: Into<Frame>,
{
    /// The next victim in turn order from the attacker's left, skipping a player a reaction made
    /// unaffected by this play; that victim's part runs, then the rest of the loop. With two
    /// players there is one victim at most, so the rest is never planned.
    fn resume(self, h: Hook<'_, C>) {
        let Hook { s, steps, .. } = h;
        let attacker = self.attacker.owner;
        let mut left = self.left;
        let mut victim = attacker;
        let next = loop {
            victim = victim.other();
            if victim == attacker {
                break None;
            }
            if left >> victim.index() & 1 == 0 {
                continue;
            }
            left &= !(1 << victim.index());
            if !self.attacker.spares(victim) {
                break Some(victim);
            }
        };
        let Some(victim) = next else { return };
        steps.attack_reaches(s, self.attacker.card, victim);
        self.victim.hit(Hook::new(s, steps), self.attacker, victim);
        if left != 0 {
            steps.push(EachOther { left, ..self }.into());
        }
    }
}

/// The attack loop holds the attacker's play, the players left to visit, and the card's victim
/// part, which declares its own fields.
impl<V: crate::frame::Holds> crate::frame::Holds for EachOther<V> {
    fn hidden(&mut self, v: &mut dyn crate::frame::Hidden) {
        let EachOther { attacker, left, victim } = self;
        crate::frame::public(attacker, v);
        crate::frame::public(left, v);
        victim.hidden(v);
    }
}

/// Read access for one hook of card `C`, as the state is when the hook starts.
#[must_use = "a hook that ignores its Hook writes no steps"]
pub(crate) struct Hook<'a, C> {
    s: &'a State,
    steps: &'a mut Steps,
    card: PhantomData<fn() -> C>,
}

impl<'a, C> Hook<'a, C> {
    /// Called by the engine and by the `frames!` and `registry!` expansions. Card code has no
    /// `Steps` to pass: only the engine can make one.
    pub(crate) fn new(s: &'a State, steps: &'a mut Steps) -> Hook<'a, C> {
        Hook { s, steps, card: PhantomData }
    }

    /// Borrowed from the `Hook`, so it cannot be used after `plan`. The reads card code may
    /// make are `State`'s `pub(crate)` methods; its fields are hidden.
    pub(crate) fn state(&self) -> &State {
        self.s
    }

    pub(crate) fn hand_size(&self, p: Player) -> u16 {
        self.s.size(Loc::Hand(p))
    }

    /// In a `PLAY` hook: whether what this play sets up for a later turn stands. `at_next_turn` is
    /// dropped without a word when it does not (the second play by a Throne Room that is not in
    /// play, Q-0020); a card that puts something aside until then asks, and so does a card that
    /// registers only after a decision, which nothing drops (Barge).
    pub(crate) fn lasts(&self) -> bool {
        self.steps.lasts()
    }

    /// Runs Way `way`'s `WAY` hook in place of `me`'s instructions (`turn::ChooseWay`).
    pub(in crate::kernel) fn way(self, way: CardId, me: Me) {
        let ran = crate::cards::Impl::of(way).is_some_and(|w| w.way(self.s, self.steps, me));
        assert!(ran, "{} is offered as a Way and has a `WAY` hook", way.name());
    }

    /// Runs the later effect `f`, which replaces the instructions of a play (`turn::ChooseWay`).
    pub(in crate::kernel) fn instead(self, f: Frame, fired: Fired) {
        crate::frame::Paused::deliver(f, self.s, self.steps, crate::frame::Delivery::Fired(fired));
    }

    /// Ends reading and starts writing steps.
    pub(crate) fn plan(self) -> Plan<'a, C> {
        Plan { steps: self.steps, card: PhantomData, looks: None }
    }
}

/// Reads of the turn that card code needs and that `State`'s fields hide from it.
impl State {
    /// The coins the turn's player has to spend.
    pub(crate) fn turn_coins(&self) -> u16 {
        self.turn.coins
    }

    pub(crate) fn debt(&self, p: Player) -> u32 {
        self.tokens[p.index()].debt
    }

    /// Whether a reaction or a Lighthouse left `p` unaffected by the play `me`.
    pub(crate) fn unaffected(&self, me: Me, p: Player) -> bool {
        me.spares(p)
    }
}

/// The steps of one hook of card `C`, run in the order written. Each step method appends one
/// step and returns a `Did`. A plan that is created and dropped as a statement (`h.plan();`)
/// fails to compile.
#[must_use = "a Plan holds the hook's steps; write them with its methods"]
pub(crate) struct Plan<'a, C> {
    steps: &'a mut Steps,
    card: PhantomData<fn() -> C>,
    /// Whose deck this hook looks at. Its end is planned when the plan is dropped, below
    /// everything the hook wrote (`EngineFrame::Looked`).
    looks: Option<Player>,
}

impl<C> Drop for Plan<'_, C> {
    fn drop(&mut self) {
        if let Some(player) = self.looks {
            self.steps.push(Frame::Engine(EngineFrame::Looked { player, n: 0 }));
        }
    }
}

/// Returned by every step. Borrows the plan, so `after` follows its step directly: no other
/// step can be written in between, and there is no `after` without a step before it (B10).
pub(crate) struct Did<'p, 'a, C> {
    plan: &'p mut Plan<'a, C>,
}

impl<C> Did<'_, '_, C> {
    /// Runs `a` with what this step did: the cards moved and the last card (B10). The outcome
    /// reaches `a` directly from the step, so a step that a window runs in between cannot
    /// overwrite it.
    pub(crate) fn after<A: After<C> + Into<Frame>>(self, a: A) {
        self.plan.card(a);
    }
}

impl<'a, C> Plan<'a, C> {
    fn step(&mut self, s: Step) -> Did<'_, 'a, C> {
        self.steps.push(Frame::Engine(EngineFrame::Step(s)));
        Did { plan: self }
    }

    fn card(&mut self, f: impl Into<Frame>) {
        self.steps.push(f.into());
    }

    /// A step that shows `p` cards of `p`'s deck where they lie. They lie apart from the deck until
    /// this hook and everything it leads to is done.
    fn look(&mut self, p: Player, s: Step) -> Did<'_, 'a, C> {
        assert!(self.looks.is_none_or(|q| q == p), "one hook looks at one deck");
        self.looks = Some(p);
        self.step(s)
    }

    /// The turn structure's own pauses. Hidden from `cards/`: a card cannot ask an
    /// engine-owned decision (B6).
    pub(in crate::kernel) fn engine(&mut self, f: EngineFrame) {
        self.steps.push(Frame::Engine(f));
    }

    pub(crate) fn add_actions(&mut self, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Actions(n)))
    }

    pub(crate) fn add_buys(&mut self, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Buys(n)))
    }

    pub(crate) fn add_coins(&mut self, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Coins(n)))
    }

    /// The turn's player may act here, before what the card plans next: asked only while `act` is
    /// possible. A card plans it where an act of that kind changes what its next instruction does, and
    /// reads the state after it in a `then`. Any number of places in one card ask one decision kind.
    pub(crate) fn may_act(&mut self, act: Act)
    where
        C: Behavior,
    {
        self.engine(EngineFrame::MayAct(MayAct { card: C::ID, act }));
    }

    /// Coins taken away, never under 0 (Poor House). Debt may be paid first, with the coins that
    /// are there: this verb makes the place for it, and `pay_coins` follows a choice that was one.
    /// Both players can count `n`.
    pub(crate) fn lose_coins(&mut self, n: u8) -> Did<'_, 'a, C>
    where
        C: Behavior,
    {
        if n > 0 {
            self.may_act(Act::PayDebt);
        }
        self.step(Step::Counter(Counter::LoseCoins(n)))
    }

    /// Coins the player has just chosen to pay (Capital City, Asceticism): the choice was a
    /// decision, where Debt may be paid, and nothing may come between it and the payment.
    pub(crate) fn pay_coins(&mut self, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::LoseCoins(n)))
    }

    /// Debt taken by an instruction, not by a purchase (Craftsman): it adds to what is held, and
    /// in a possessed turn the possessor takes it (Possession, Debt).
    pub(crate) fn take_debt(&mut self, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Debt(n)))
    }

    /// Potions to spend this turn (Potion, Dominion-Alchemy-Rules p.2).
    pub(crate) fn add_potions(&mut self, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Potions(n)))
    }

    /// Every card costs `n` coins less for the rest of this turn (Highway, Hinterlands-2022 p.5).
    pub(crate) fn lower_costs(&mut self, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Cheaper(n)))
    }

    /// Victory tokens (Tomb). In a possessed turn they stay with `p`, the possessed player too.
    pub(crate) fn add_vp(&mut self, p: Player, n: i8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::VpTokens(p, n)))
    }

    /// `p` gets `n` Coffers ("+n Coffers"). Spending them is the engine's: no card asks for it.
    pub(crate) fn add_coffers(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Coffers(p, n)))
    }

    /// `p` gets `n` Villagers ("+n Villagers"). Spending them is the engine's.
    pub(crate) fn add_villagers(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Villagers(p, n)))
    }

    /// `p` gets `n` Favors ("+n Favors").
    pub(crate) fn add_favors(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::Favors(p, n)))
    }

    /// `p` pays the Ally `n` Favors: the first step of an Ally's trigger, before what they buy, which
    /// they buy also when it then does nothing. The trigger is `Live::Table` and optional, its `WANTS`
    /// asks for `State::favors(f.player) >= n`, and `p` is `f.player`: who gained the card, whoever's
    /// turn it is. A window offers the Ally once; one that "may repeat" asks again itself, while the
    /// player can pay (Cave Dwellers). One that reads the Favors and takes none (League of Bankers)
    /// plans no payment.
    pub(crate) fn spend_favors(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::SpendFavors(p, n)))
    }

    /// `p` returns `n` Coffers for no coin (Butcher). The card asks how many, at most
    /// `State::coffers`.
    pub(crate) fn remove_coffers(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::RemoveCoffers(p, n)))
    }

    /// `p` gets their -1 Card token (Relic, Borrow, Raid). `State::has_minus_card` says whether it
    /// is on the deck already (Borrow). The draw steps take it off.
    pub(crate) fn give_minus_card(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::MinusCard(p)))
    }

    /// `p` gets their -1 coin token (Ball, Bridge Troll). The next coins take it off.
    pub(crate) fn give_minus_coin(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::MinusCoin(p)))
    }

    /// `p` gets coins in the other player's turn: they only take the -1 coin token.
    pub(crate) fn coins_out_of_turn(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::NoMinusCoin(p)))
    }

    /// Turns `p`'s Journey token over (Ranger, Giant, Pilgrimage). Plan a `then` after it and read
    /// `State::journey_face_down` there for the face it shows.
    #[allow(dead_code, reason = "a verb for the card units that wait for the tokens")]
    pub(crate) fn flip_journey(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::Counter(Counter::FlipJourney(p)))
    }

    // --- Moves. The verb fixes who sees the card (`zones::Move`, B1). Each verb that takes
    // cards from a deck that is too short first fixes every card left in it, then puts the
    // shuffled discard pile beneath them (Dominion2nd p.8). ----------------------------------

    /// One step for `n` cards, seen by the owner. It can pause in the middle: a shuffle is a
    /// point other cards can react to (G1). `after` receives the last card drawn.
    pub(crate) fn draw(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Draw { player: p, left: n, kind: Drawing::Cards })
    }

    /// The draws of an instruction to draw until the hand holds a number of cards (Library, Jack
    /// of All Trades): all `n` are drawn, and the -1 Card token is lost on the way. Every such
    /// card uses this verb, not `draw`.
    pub(crate) fn draw_up(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Draw { player: p, left: n, kind: Drawing::UpTo })
    }

    /// The top `n` cards of the deck, which `p` looked at and put back, into the hand, seen by `p`
    /// alone (Catacombs). No draw: the -1 Card token stays.
    pub(crate) fn take_looked(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::Draw { player: p, left: n, kind: Drawing::Take })
    }

    /// Looks at the top `n` cards of `p`'s deck: they are known to `p`, and keep their positions.
    /// Until the card is done they lie apart: whatever else happens to the deck in between happens
    /// to the cards under them (`turn::apart`). `State::looked` counts those still there.
    ///
    /// A card whose text goes on to draw, reveal or gain onto the deck after it puts cards back must
    /// plan `put_back` first, once they are in their order (Catacombs, before its draw). Without it
    /// the later step passes over the cards put back; nothing else reports the omission. Two or more
    /// put back in an order the player chooses go by `place_known`, for the first of them too.
    pub(crate) fn look_top(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.look(p, Step::Look { player: p, n })
    }

    /// The cards `p` looks at are back on the deck, before the card is done.
    pub(crate) fn put_back(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::PutBack { player: p })
    }

    /// The second of the cards `p` looks at trades places with the first. They lie apart, so this
    /// moves nothing in the game: it puts the card a decision is about on top.
    pub(crate) fn swap_looked(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::SwapLooked { player: p })
    }

    // Patron hears every card of its player's that a card's text has revealed, wherever it lies. No step
    // says yet that it did so. The places are `reveal` (also of a Reaction that shows itself: Moat),
    // `reveal_hand`, `reveal_top`, `reveal_in_place` and its `_again`, `reveal_discard`,
    // `reveal_topdeck`, `discard_to_hand`, and `reveal_moved` (Tunnel). Not where cards are only in
    // sight: a trash, a discard, `top_to_hand` and `shown_to_hand` after the reveal, a card set aside.

    /// Reveals a card in hand to both players. It stays in hand.
    pub(crate) fn reveal(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::Reveal { player: p, card })
    }

    pub(crate) fn reveal_hand(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::RevealHand { player: p })
    }

    /// Reveals the top `n` cards of `p`'s deck into `p`'s open set-aside group, face up.
    pub(crate) fn reveal_top(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::RevealTop { player: p, n })
    }

    /// Reveals the top `n` cards of `p`'s deck to both players. They keep their positions, and lie
    /// apart as the cards of `look_top` do.
    /// `after` receives the top one.
    pub(crate) fn reveal_in_place(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.look(p, Step::RevealInPlace { player: p, n })
    }

    /// `reveal_in_place` once more under the look this card already holds, after it put back or
    /// took what it saw (a reveal-until keeps one look, not one for each card shown).
    pub(crate) fn reveal_in_place_again(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::RevealInPlace { player: p, n })
    }

    /// The top card of `p`'s deck to `p`'s hand, shown to both (Will-o'-Wisp, after
    /// `reveal_in_place`).
    pub(crate) fn top_to_hand(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::TopToHand { player: p })
    }

    /// One card of kind `card` among the `n` that `reveal_in_place` showed and that still lie there, to
    /// `p`'s hand, shown to both. The others keep their places, and both players still know them.
    pub(crate) fn shown_to_hand(&mut self, p: Player, card: Slot, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::ShownToHand { player: p, card, n })
    }

    /// Shows `p`'s whole discard pile to both players (Bad Omens, when fewer than two Coppers).
    pub(crate) fn reveal_discard(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::RevealDiscard { player: p })
    }

    /// `p` looks through `p`'s discard pile (Harbinger): known to `p`, and in a possessed turn to
    /// the possessor, who chooses from it (Dominion-Alchemy-Rules p.5).
    pub(crate) fn look_discard(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::LookDiscard { player: p })
    }

    pub(crate) fn gain(&mut self, p: Player, card: Slot, to: GainTo) -> Did<'_, 'a, C> {
        self.step(Step::Gain { player: p, card, to, own: true, bought: false })
    }

    /// The gain of a card `p` bought.
    pub(in crate::kernel) fn gain_bought(&mut self, p: Player, card: Slot, to: GainTo) -> Did<'_, 'a, C> {
        self.step(Step::Gain { player: p, card, to, own: true, bought: true })
    }

    /// A gain that the gained card's own trigger does not act on (Port's second Port). Everything
    /// else that acts on a gain does.
    pub(crate) fn gain_plain(&mut self, p: Player, card: Slot, to: GainTo) -> Did<'_, 'a, C> {
        self.step(Step::Gain { player: p, card, to, own: false, bought: false })
    }

    /// `p` gains `card` from the trash, a gain like any other (Lurker, Graverobber). Nothing when no
    /// copy is there.
    #[allow(dead_code, reason = "made by a verb no card uses yet")]
    pub(crate) fn gain_from_trash(&mut self, p: Player, card: Slot, to: GainTo) -> Did<'_, 'a, C> {
        self.step(Step::GainFromTrash { player: p, card, to })
    }

    // --- The card a window is about: just gained, trashed or discarded. --------------------
    //
    // For a hook that a window runs (a trigger, a pending effect), and for the answer to a question
    // it asked. The engine finds the card, and nothing happens once it has left the place its move
    // put it: `Fired::lies` says so beforehand. Whose card it is, the engine knows too: the
    // possessor's in a possessed turn. Both players see the card and where it goes.

    /// Puts it on top of its player's deck, or into the hand, the trash (its trash window opens) or
    /// a waiting effect's group.
    pub(crate) fn take_moved(&mut self, to: TakeTo) -> Did<'_, 'a, C> {
        self.step(Step::TakeMoved { to })
    }

    /// Its player plays it from there. The card must be one that can be played.
    #[allow(dead_code, reason = "made by a verb no card uses yet")]
    pub(crate) fn play_moved(&mut self) -> Did<'_, 'a, C> {
        self.step(Step::PlayMoved)
    }

    /// Shows it, in the discard pile (Tunnel). `play_moved` shows it by itself.
    pub(crate) fn reveal_moved(&mut self) -> Did<'_, 'a, C> {
        self.step(Step::RevealMoved)
    }

    pub(crate) fn trash(&mut self, p: Player, card: Slot, from: Loc) -> Did<'_, 'a, C> {
        self.step(Step::Trash { player: p, card, from, unheard: None })
    }

    /// A trash that the landscape at index `by`, whose text it is, does not act on
    /// (`State::landscape_index`; Sewers). Everything else that acts on a trash does.
    pub(crate) fn trash_unheard(&mut self, p: Player, card: Slot, from: Loc, by: Option<u8>) -> Did<'_, 'a, C> {
        self.step(Step::Trash { player: p, card, from, unheard: by })
    }

    pub(crate) fn discard(&mut self, p: Player, card: Slot, from: Loc) -> Did<'_, 'a, C> {
        self.step(Step::Discard { player: p, card, from })
    }

    /// Hand to the top of the deck. Always seen by the owner only.
    pub(crate) fn topdeck(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::Topdeck { player: p, card })
    }

    /// Hand to the top of the deck, shown to both on the way (Bureaucrat). One verb, so the
    /// visibility never depends on what happened before.
    pub(crate) fn reveal_topdeck(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::RevealTopdeck { player: p, card })
    }

    /// Discard pile to the top of the deck after a search of the pile, seen by the owner.
    pub(crate) fn discard_to_deck(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::DiscardToDeck { player: p, card })
    }

    /// `n` copies of a card the effect names from the discard pile to the top of the deck at once,
    /// so both players know them (Bad Omens' Coppers).
    pub(crate) fn discard_to_deck_shown(&mut self, p: Player, card: Slot, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::DiscardToDeckShown { player: p, card, n })
    }

    /// A card of `p`'s discard pile, chosen after `look_discard`, to `p`'s hand, revealed
    /// (Settlers, Bustling Village). Both players know it there.
    pub(crate) fn discard_to_hand(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::DiscardToHand { player: p, card, shown: true })
    }

    /// `discard_to_hand` without the reveal (Mountain Village): the other player learns the card
    /// only when it was the pile's top.
    pub(crate) fn take_discard(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::DiscardToHand { player: p, card, shown: false })
    }

    /// Hand to the open set-aside group, face up.
    pub(crate) fn set_aside(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::SetAside { player: p, card })
    }

    /// Hand to the Tavern mat (Miser's Copper). Public.
    pub(crate) fn hand_to_tavern(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::HandToTavern { player: p, card })
    }

    /// A card of `p`'s open set-aside group to `p`'s hand. A card that reveals until it finds one
    /// (Sage) shows each by `reveal_top`, takes the one it wants by this, and discards the rest by
    /// `discard_aside`: no look stays open however long the search.
    pub(crate) fn aside_to_hand(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::AsideToHand { player: p, card })
    }

    /// A card of `p`'s open set-aside group to the top of the deck, where `p` alone knows it
    /// unless `shown` (Rabble).
    pub(crate) fn aside_to_deck(&mut self, p: Player, card: Slot, shown: bool) -> Did<'_, 'a, C> {
        self.step(Step::AsideToDeck { player: p, card, shown })
    }

    /// Discards the `i`-th card from the top of `p`'s deck, face up. The other player sees the
    /// position, as for `trash_from_deck`: one of several cards that `p` looks at leaves by `discard`
    /// or `trash` from `Loc::DeckTop`, which names the cards looked at.
    pub(crate) fn discard_from_deck(&mut self, p: Player, i: u8) -> Did<'_, 'a, C> {
        self.step(Step::DiscardFromDeck { player: p, i })
    }

    /// Discards the top `n` cards of `p`'s deck, which `p` has seen, at once: the number is
    /// public, and one of them on top.
    pub(crate) fn discard_top(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::DiscardTop { player: p, n })
    }

    /// Trashes the top `n` cards of `p`'s deck, which `p` has seen, at once: all move before the
    /// first trash window opens.
    pub(crate) fn trash_top(&mut self, p: Player, n: u8) -> Did<'_, 'a, C> {
        self.step(Step::TrashTop { player: p, n })
    }

    /// Discards at once some of the cards `p` revealed in place: those at the `positions` whose bit
    /// is set, bit 0 the top. The others stay in their order, known to both players.
    pub(crate) fn discard_from_top(&mut self, p: Player, positions: u8) -> Did<'_, 'a, C> {
        self.step(Step::DiscardFromTop { player: p, positions })
    }

    /// Trashes `p`'s whole hand at once: all move before the first trash window opens.
    pub(crate) fn trash_hand(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::TrashHand { player: p })
    }

    pub(crate) fn trash_from_deck(&mut self, p: Player, i: u8) -> Did<'_, 'a, C> {
        self.step(Step::TrashFromDeck { player: p, i })
    }

    /// Of the known cards `p` puts back at deck positions `at` to `end` (0 is the top, `end` not
    /// included), a card of kind `card` goes to position `at`. Seen by the owner. Repeated for
    /// `at = 0, 1, ...`, it puts several known cards back in a chosen order (Sentry, The Sun's
    /// Gift). Plan it for every answer, the order they lie in too: the other player's marks on
    /// those positions must go whatever the order.
    pub(crate) fn place_known(&mut self, p: Player, card: Slot, at: u8, end: u8) -> Did<'_, 'a, C> {
        self.step(Step::PlaceKnown { player: p, card, at, end })
    }

    /// Discards `p`'s whole open set-aside group.
    pub(crate) fn discard_aside(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::DiscardAside { player: p, only: None })
    }

    /// Discards, at once, the cards of `p`'s open set-aside group that have type `t` (Famine's
    /// Actions); the rest stay in the group. `t` is one type, such as `Types::ACTION`, or two
    /// (Rabble's Actions and Treasures).
    pub(crate) fn discard_aside_of(&mut self, p: Player, t: Types) -> Did<'_, 'a, C> {
        self.step(Step::DiscardAside { player: p, only: Some([t.lowest(), t.highest()]) })
    }

    /// Shuffles `p`'s open set-aside group into `p`'s deck: every card of the deck and the group
    /// becomes an unknown position (Famine).
    pub(crate) fn shuffle_aside_into_deck(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::ShuffleAsideIntoDeck { player: p })
    }

    /// The deck and the discard pile to the hand: `p` sees every card, and the other player how many.
    pub(crate) fn piles_to_hand(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::PilesToHand { player: p })
    }

    /// The whole hand shuffled into the deck.
    pub(crate) fn shuffle_hand_into_deck(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::ShuffleIntoDeck { from: Loc::Hand(p) })
    }

    /// The selected cards of the hand or the discard pile stay, and the rest is shuffled into the deck,
    /// also when that is none. The other player learns how many stayed.
    pub(crate) fn shuffle_unselected(&mut self, sel: Selection) -> Spent {
        self.step(Step::ShuffleIntoDeck { from: sel.from });
        Spent::of(sel)
    }

    /// Puts `p`'s whole deck into the discard pile, unseen.
    pub(crate) fn deck_to_discard(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::DeckToDiscard { player: p })
    }

    pub(crate) fn discard_selected(&mut self, sel: Selection) -> Spent {
        let from = sel.from;
        self.step(Step::DiscardSelected { from });
        Spent::of(sel)
    }

    /// `discard_selected` with every card shown to both players (Shepherd, Opulent Castle).
    pub(crate) fn discard_selected_shown(&mut self, sel: Selection) -> Spent {
        let from = sel.from;
        self.step(Step::DiscardShown { from });
        Spent::of(sel)
    }

    pub(crate) fn trash_selected(&mut self, sel: Selection) -> Spent {
        let from = sel.from;
        self.step(Step::TrashSelected { from });
        Spent::of(sel)
    }

    /// The cards of the hand `sel` marks stay in it: this turn's Clean-up discards the others. Only
    /// from a trigger at `When::HandCleanup`, right before that discard, which takes the marks
    /// (Coastal Haven).
    pub(crate) fn keep_selected(&mut self, sel: Selection) -> Spent {
        assert!(matches!(sel.from, Loc::Hand(_)), "only cards of the hand are kept");
        Spent::of(sel)
    }

    /// Moves this card, the one `me` played, from play to its owner's Tavern mat (Reserve
    /// cards). Nothing moves once it has left play, even when a copy of its kind is in play again
    /// (Dominion-Rules-DarkAges p.4).
    pub(crate) fn to_tavern(&mut self, me: Me) -> Did<'_, 'a, C> {
        self.step(Step::MoveThis { me, to: Loc::Tavern(me.owner) })
    }

    /// Moves this card, the one `me` played, from play onto its owner's deck, in sight of both, as
    /// `to_tavern` (Crew).
    pub(crate) fn to_deck(&mut self, me: Me) -> Did<'_, 'a, C> {
        self.step(Step::MoveThis { me, to: Loc::Deck(me.owner) })
    }

    /// Moves this card, the one `me` played, from play to its owner's Island mat, as `to_tavern`.
    pub(crate) fn to_island_mat(&mut self, me: Me) -> Did<'_, 'a, C> {
        self.step(Step::MoveThis { me, to: Loc::IslandMat(me.owner) })
    }

    /// Trashes this card, the one `me` played, from play. `after` receives `moved: 0` when it was
    /// not in play as this play left it.
    pub(crate) fn trash_this(&mut self, me: Me) -> Did<'_, 'a, C> {
        self.step(Step::MoveThis { me, to: Loc::Trash })
    }

    /// Trashes the card of `play` from play, once its plays are over (Procession). `after` receives
    /// `moved: 0` when it has left play since: a copy of its kind in play is another card.
    pub(crate) fn trash_played(&mut self, play: PlayId) -> Did<'_, 'a, C> {
        let (host, this) = match play.host() {
            Some(host) => (host, This::InPlay),
            None => (PlayRef::UNUSED, This::Aside),
        };
        self.step(Step::MoveThis { me: Me::new(play.owner, host, this, play.card), to: Loc::Trash })
    }

    /// Hand to the Island mat, face up.
    pub(crate) fn hand_to_island_mat(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::ToMat { player: p, card, mat: Loc::IslandMat(p) })
    }

    /// The top card of `p`'s deck to `p`'s Native Village mat, face down.
    pub(crate) fn top_to_village(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::TopToVillage { player: p })
    }

    /// Every card on `p`'s Native Village mat to `p`'s hand.
    pub(crate) fn village_to_hand(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::VillageToHand { player: p })
    }

    /// A card from hand, set aside face down for a waiting effect.
    pub(crate) fn set_aside_down(&mut self, group: Group, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::SetAsideDown { player: group.owner(), card, to: Loc::Waiting(group) })
    }

    /// A card from hand, set aside face down for the rest of the game: the play that sets it aside
    /// has lost the effect that would bring it back (`Hook::lasts`).
    pub(crate) fn strand(&mut self, p: Player, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::SetAsideDown { player: p, card, to: Loc::Stranded(p) })
    }

    /// A card a waiting effect set aside, back to its owner's hand.
    pub(crate) fn return_to_hand(&mut self, group: Group, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::Return { card, group })
    }

    // --- A play's own group of set-aside cards (Archive, Gear, Crypt). --------------------
    //
    // A play takes `State::free_group` when it has a card to set aside, moves cards there at
    // once, and calls `keep_group`: the card's `GROUP` hook then runs at the start of each of the
    // owner's turns, and the card stays in play, while the group holds a card. Nothing says when
    // it ends: `return_group` in the hook ends it at the next turn (Gear), a pick of one card each
    // time makes it last (Archive, Crypt). Keep nothing for an empty group. A play whose effects
    // are lost (`Hook::lasts`) uses `strand_group` instead.

    /// `me`'s play keeps `group`, which holds a card.
    pub(crate) fn keep_group(&mut self, me: Me, group: Group) {
        self.steps.defer_group(GroupEffect::new(group, me));
    }

    /// The top card of the group owner's deck, face down into `group` (Archive).
    pub(crate) fn set_aside_top(&mut self, group: Group) -> Did<'_, 'a, C> {
        self.step(Step::TopToWaiting { player: group.owner(), group })
    }

    /// The picked cards, of the group owner's hand (Gear) or cards in play (Crypt), face down
    /// into `group`.
    pub(crate) fn set_aside_selected(&mut self, group: Group, sel: Selection) -> Spent {
        self.step(Step::SetAsideSelected { from: sel.from, group });
        Spent::of(sel)
    }

    /// Every card of `group` to its owner's hand (Gear).
    pub(crate) fn return_group(&mut self, group: Group) -> Did<'_, 'a, C> {
        self.step(Step::ReturnGroup { group })
    }

    /// Every card of `group` stays set aside to the end of the game.
    pub(crate) fn strand_group(&mut self, group: Group) -> Did<'_, 'a, C> {
        self.step(Step::StrandGroup { group })
    }

    /// Moves this card, the one `me` played, from play back to its pile (Horse), as `to_tavern`.
    pub(crate) fn to_pile(&mut self, me: Me) -> Did<'_, 'a, C> {
        self.step(Step::MoveThis { me, to: Loc::Supply })
    }

    // --- Turn and other effects. ----------------------------------------------------------

    pub(crate) fn extra_turn(&mut self, p: Player, kind: TurnKind) -> Did<'_, 'a, C> {
        self.step(Step::ExtraTurn { player: p, kind })
    }

    /// Back to the Action phase if this is the Buy phase of `p`'s own turn, which ends first with what
    /// acts then; nothing otherwise. What is left of the plan runs in the Action phase. The Buy phase
    /// comes again after it, from its start.
    pub(crate) fn return_to_action(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::ReturnToAction { player: p })
    }

    /// The cost of the card being bought (`Price`).
    pub(crate) fn pay_cost(&mut self, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::PayCost { card })
    }

    pub(crate) fn set_flag(&mut self, f: Flag) -> Did<'_, 'a, C> {
        self.step(Step::SetFlag(f))
    }

    /// This turn's Clean-up draws `by` cards more, fewer when negative (Expedition: 2; Outpost,
    /// whose hand is 3 and not 5: -2, once a turn). Each change adds to the others.
    pub(crate) fn cleanup_draw(&mut self, by: i8) -> Did<'_, 'a, C> {
        self.step(Step::CleanupDraw(by))
    }

    /// Druid: receives one of its set-aside Boons, which stays set aside.
    pub(crate) fn receive_druid_boon(&mut self, p: Player, boon: Boon) -> Did<'_, 'a, C> {
        self.step(Step::ReceiveBoon { player: p, held: Some(boon) })
    }

    /// `p` receives the next Boon.
    pub(crate) fn receive_boon(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::ReceiveBoon { player: p, held: None })
    }

    /// Turns over the next Boon and holds it for this card, in neither pile (`State::turned_boon`).
    /// Every one turned over is spent by `spend_boon`.
    pub(crate) fn turn_boon(&mut self) -> Did<'_, 'a, C> {
        self.step(Step::TurnBoon)
    }

    /// `p` receives a Boon this card turned over, which the card still holds.
    pub(crate) fn receive_turned(&mut self, p: Player, boon: Boon) -> Did<'_, 'a, C> {
        self.step(Step::ReceiveBoon { player: p, held: Some(boon) })
    }

    /// The card lets go of a Boon it turned over: to the discard pile, or, `received` by `p` and
    /// of the kind kept, in front of `p` until Clean-up.
    pub(crate) fn spend_boon(&mut self, p: Player, boon: Boon, received: bool) -> Did<'_, 'a, C> {
        self.step(Step::SpendBoon { player: p, boon, received })
    }

    /// `p` receives the next Hex.
    pub(crate) fn receive_hex(&mut self, p: Player) -> Did<'_, 'a, C> {
        self.step(Step::ReceiveHex { player: p, hex: None })
    }

    /// Turns over the next Hex; every other player not made unaffected by `attack` follows that
    /// one Hex (Dominion-Nocturne-Rules p.3).
    pub(crate) fn hex_others(&mut self, attack: Me) -> Did<'_, 'a, C> {
        self.step(Step::HexOthers(attack))
    }

    /// `p` takes this side of a State. A two-sided State is one card, so the other side goes
    /// (Misery turns Miserable into Twice Miserable).
    pub(crate) fn take_state(&mut self, p: Player, state: StateCard) -> Did<'_, 'a, C> {
        self.step(Step::TakeState { player: p, state })
    }

    /// `p` returns a State it holds (Deluded and Envious at the start of the Buy phase).
    pub(crate) fn return_state(&mut self, p: Player, state: StateCard) -> Did<'_, 'a, C> {
        self.step(Step::ReturnState { player: p, state })
    }

    /// `p` takes an Artifact, from the other player when they hold it (Flag Bearer). Nothing
    /// happens when `p` holds it already. The card that gives one lists it in `COMPANIONS`; what
    /// it does is in the Artifact's own card file, as a trigger that is `Live::Held`, or where the
    /// engine or a card reads `State::holder` (Flag, Lantern).
    pub(crate) fn take_artifact(&mut self, p: Player, artifact: Artifact) -> Did<'_, 'a, C> {
        self.step(Step::TakeArtifact { player: p, artifact })
    }

    /// Inheritance: `p` bought it; `card`, when one qualified, leaves the Supply to be set aside
    /// for the game under `p`'s Estate token.
    pub(crate) fn inherit(&mut self, p: Player, card: Option<Slot>) -> Did<'_, 'a, C> {
        self.step(Step::Inherit { player: p, card })
    }

    /// Marks `p` unaffected by the attack a reaction answers (Moat).
    pub(crate) fn unaffected(&mut self, p: Player, attack: AttackId) -> Did<'_, 'a, C> {
        self.step(Step::Unaffected { player: p, attack: attack.host })
    }

    // --- Pauses and continuations. Each takes only structs listed in the card's `frames!`
    // and implemented for this card. ----------------------------------------------------------

    /// Pauses on a decision.
    pub(crate) fn ask<D: Decide<C> + Into<Frame>>(&mut self, d: D) {
        self.card(d);
    }

    /// Asks `p.subject()` for a set of cards (G3).
    pub(crate) fn pick<P: Selects<C>>(&mut self, p: P) {
        self.card(p);
    }

    /// Runs `t` after the steps written before it have resolved.
    pub(crate) fn then<T: Then<C> + Into<Frame>>(&mut self, t: T) {
        self.card(t);
    }

    /// Runs `victim.hit` for each other player not made unaffected by a reaction to this play.
    pub(crate) fn attack_others<V: Victim<C>>(&mut self, attacker: Me, victim: V)
    where
        EachOther<V>: Into<Frame>,
    {
        let left = 1 << attacker.owner.other().0;
        self.card(EachOther { attacker, left, victim });
    }

    // --- Later effects. Registering is not a step: no card can react to it, and nothing can
    // observe it before the hook returns. A later frame carries nothing of its own; it takes
    // its player from `Fired::player` (`frames!` checks that it is zero-sized).
    //
    // Which verb: what happens once at the start of the next turn, `at_next_turn`; once at a named
    // moment of this turn, or at the first of its kind, `this_turn`; "the next time you gain (or
    // play) .. this turn", `next_time_this_turn`; "once this turn, when you gain .., you may",
    // `once_this_turn`; "this turn, each time you gain
    // (or trash, or discard) a card", `each_time`. "Until your next turn, when another player ..":
    // `each_time_for_others` when it happens to them (they gain, they discard) and
    // `watch_others` when it happens to the card's owner. "Until your next turn, Attacks other
    // players play don't affect you", `unaffected_until_next_turn`. "Until your next turn, their
    // first .. does this instead of what it says", `instead_for_others`. "The next time you ..",
    // in this turn or a later one, `next_time`; "at the start of each of your turns for the rest
    // of the game", `each_turn`. The condition on the event is the frame's `Later::wants`.
    //
    // At the borders of the phases, for the cards still to come (`turn::When`):
    // - the Buy phase ends, `When::BuyPhaseEnd`, once for each end of the turn. Merchant Guild:
    //   `each_time` there, `State::gained_in_buy_phase` Coffers. Hermit: `each_time`, and its own card
    //   goes back if that number is 0. Exploration, Pageant: a trigger that is `Live::Owned`, twice in
    //   a turn with two ends (Q-0200);
    // - back to the Action phase, `return_to_action`: Cavalry in its own trigger of the gain; Launch
    //   and Continue from `BUY`, Continue before it plays its card, which it so plays in that phase;
    // - a card leaves play, `When::LeavesPlay`. The card's own trigger, `Live::Moved` with `take_moved`:
    //   Merchant Camp, Tent (optional), Capital (not optional: its player may not leave it unnamed).
    //   Horn: `Live::Held`, optional; `WANTS` is not asked for one held, so its unit adds that. Way of
    //   the Frog, Scheme, Herbalist: an effect of this turn, which the window takes as one that must
    //   act. Scheme and Herbalist may decline and then wait for a later card (Q-0070): `once_this_turn`
    //   at `LeavesPlay`, which `heard_leaving` takes as one its player may leave;
    // - Clean-up starts, `When::CleanupStart`: Alchemist and Walled Village are `Live::InPlay` with a
    //   `WANTS`; Improve registers `this_turn`; Friendly is a Trait and Encampment waits set aside,
    //   neither of which this window lists yet.
    //
    // The cards that use a gain of this turn or their own card later, still to come:
    // - Rush: `next_time_this_turn` at `Gain`, `t.wants` an Action whether or not it lies there, then
    //   `play_moved`: of two, the first plays the card and the second finds it gone, both used up;
    // - Charm: `next_time_this_turn` at `Gain`, and `t` asks which card, or none;
    // - Sailor: `once_this_turn` at `Gain` for a Duration that lies there, then `play_moved`;
    // - Cargo Ship: `once_this_turn_for`, then `take_moved` to a free group and `keep_group` with
    //   `Fired::me`, which alone keeps it in play;
    // - Cabin Boy: `at_next_turn`, then `trash_this` of `Fired::me`, for which it wants no card when
    //   that is `None`.
    // Each that plays a gained card says which in its row in `RUNS` (`plays_gained`).
    //
    // An Attack registers from its `Victim::hit`, so that a player it does not affect is not
    // heard; the hook runs after `PLAY`, where `Hook::lasts` says whether what lasts past the turn
    // stands: a play for which it does not makes no such attack (Swamp Hag). ------------------

    /// Run `t` for `owner` as their next turn of any kind begins, before the window of its start and
    /// anything in it, once a registration. No card is kept in play for it (Donate, which has no
    /// other user).
    pub(crate) fn before_next_turn<L: Later<C> + Into<Frame>>(&mut self, owner: Player, t: L) {
        self.steps.defer_this_turn(owner, When::TurnBegins, Policy::NEXT_START, Some(t.into()));
    }

    /// A Duration's later half: run `t` at the start of `me`'s owner's next turn. `me.host`
    /// stays in play until it has run.
    pub(crate) fn at_next_turn<L: Later<C> + Into<Frame>>(&mut self, me: Me, t: L) {
        self.steps.defer(me, When::StartOfTurn, Policy::NEXT_START, Some(t.into()));
    }

    /// `at_next_turn` of a play that set `card` aside in the group its card's plays share (Haven):
    /// when the play loses `t`, that card stays set aside for the rest of the game.
    pub(crate) fn at_next_turn_for<L: Later<C> + Into<Frame>>(&mut self, me: Me, t: L, card: Slot) {
        self.steps.defer_for(me, When::StartOfTurn, Policy::NEXT_START, Some(t.into()), Some(card));
    }

    /// Keeps `me.host` in play until the start of `me`'s owner's next turn and does nothing
    /// else: the entry is never offered in a window, and it is used up when that turn starts
    /// (Outpost, Seaside2nd p.5).
    pub(crate) fn hold_until_next_turn(&mut self, me: Me) {
        self.steps.defer(me, When::StartOfTurn, Policy::HOLD, None);
    }

    /// Until `me`'s owner's next turn starts, run `t` after every `when` of another player that
    /// `t.wants`, once a registration (Swamp Hag, Haunted Woods, Blockade). It stands in the window
    /// of the player it happens to, `Fired::subject`, who picks its order among their own;
    /// `Fired::player` is `me`'s owner. `me.host` stays in play until then. List `t` as `each`. For
    /// `Gain` and `Trash` the row in `RUNS` needs `on_gain` or `on_trash`, as for `each_time`. A
    /// window of a play (`Played`, `ActionResolved`: Corsair, Frigate) would keep marks below it,
    /// which `Kingdom::stack_bound` does not count: the first card that needs one adds them.
    pub(crate) fn each_time_for_others<L>(&mut self, me: Me, when: When, t: L)
    where
        L: Later<C> + EachTime + Into<Frame>,
    {
        debug_assert!(marks_counted(when), "the stack bound counts no marks at {when:?}");
        self.steps.defer(me, when, Policy::OTHERS_EACH_TIME, Some(t.into()));
    }

    /// Until `me`'s owner's next turn starts, run `t` for `me`'s owner after every gain of another
    /// player that `t.wants`, once a registration (Monkey). It stands in a window of its own, after
    /// the gainer's when the turn is the gainer's (W2), and `me`'s owner is asked what it asks.
    /// The frames that wait below that window are the turn player's: one of them that names a card
    /// `me`'s owner may not know must settle before the gain. `me.host` stays in play until then.
    /// List `t` as `each`.
    #[expect(dead_code, reason = "Monkey's unit; `gain_bound` then counts the second window and its marks")]
    pub(crate) fn watch_others<L>(&mut self, me: Me, t: L)
    where
        L: Later<C> + EachTime + Into<Frame>,
    {
        self.steps.defer(me, When::Gain, Policy::WATCH_OTHERS, Some(t.into()));
    }

    /// Until `me`'s owner's next turn starts, no Attack another player plays affects them, as if
    /// they had shown a Moat to each (Lighthouse, Guardian). An Attack played before is not
    /// touched. `me.host` stays in play until then. The card's `RUNS` row says `holds`.
    pub(crate) fn unaffected_until_next_turn(&mut self, me: Me) {
        self.steps.defer(me, When::AttackPlayed, Policy::OTHERS_STANDING, None);
    }

    /// Until `me`'s owner's next turn starts, a play of another player that `t.wants` runs `t`
    /// instead of the card's instructions, once however many copies wait (Enchantress,
    /// Highwayman). `t.wants` is asked as the card is played, before the play counts
    /// (`State::first_action`), with the play in `Fired::play` and its player in `Fired::subject`.
    /// A game with a Way lets that player use the Way in its place. `me.host` stays in play until
    /// then. List `t` as `later`. The self-check's records tell the play by `asks_way` and `replaced`
    /// (`selfcheck.rs`), which know the first Action of a turn: another condition goes there.
    pub(crate) fn instead_for_others<L: Later<C> + Into<Frame>>(&mut self, me: Me, t: L) {
        self.steps.defer(me, When::Instructions, Policy::OTHERS_STANDING, Some(t.into()));
    }

    /// Run `t` for `me`'s owner at the next `when` of theirs that `t.wants`, in this turn or any
    /// later one; `me.host` stays in play until then (Secluded Shrine, Abundance). Two copies
    /// both answer the one event.
    #[expect(dead_code, reason = "for the card units that wait for it (Secluded Shrine, Abundance)")]
    pub(crate) fn next_time<L: Later<C> + Into<Frame>>(&mut self, me: Me, when: When, t: L) {
        self.steps.defer(me, when, Policy::NEXT_TIME, Some(t.into()));
    }

    /// Run `t` at the start of each later turn of `me`'s owner, for the rest of the game; `me.host`
    /// stays in play (Hireling, Samurai). List `t` as `each`.
    #[expect(dead_code, reason = "Hireling's and Samurai's units; `setup::START` then counts the window's marks")]
    pub(crate) fn each_turn<L>(&mut self, me: Me, t: L)
    where
        L: Later<C> + EachTime + Into<Frame>,
    {
        self.steps.defer(me, When::StartOfTurn, Policy::EACH_TURN, Some(t.into()));
    }

    /// A delayed effect for the rest of this turn, with no card kept in play: run `t` for
    /// `owner` once a registration when `when` happens and `t.wants` it (Merchant, The River's Gift).
    /// It stands in every open window it wants, the inner one of two too: for a gain or a play that
    /// can happen inside another, `next_time_this_turn`. It
    /// expires once this turn is over, after the `TurnEnd` window.
    pub(crate) fn this_turn<L: Later<C> + Into<Frame>>(&mut self, owner: Player, when: When, t: L) {
        self.steps.defer_this_turn(owner, when, Policy::THIS_TURN, Some(t.into()));
    }

    /// "The next time you gain (or play) .. this turn": run `t` for `owner` at the first `when` of
    /// theirs that `t.wants`, once for each registration made before it (Mirror, Kiln). All of them
    /// belong to that event, also when another one happens inside its window before they act. What
    /// `t.wants` refuses does not use them up, so it asks what the event is, and `t` itself asks
    /// whether the card still lies there and whether its player wants to. `when`: `Gain`, with
    /// `on_gain` in the row in `RUNS`, or `Played`, with `first`. List `t` as `each`.
    pub(crate) fn next_time_this_turn<L>(&mut self, owner: Player, when: When, t: L)
    where
        L: Later<C> + EachTime + Into<Frame>,
    {
        debug_assert!(matches!(when, When::Gain | When::Played), "one event has one window at {when:?}");
        self.steps.defer_this_turn(owner, when, Policy::NEXT, Some(t.into()));
    }

    /// "Once this turn, when you gain ..., you may": run `t` for `owner` at one `when` of theirs, once a
    /// registration (Mining Road, Sailor). The window offers it beside Stop, one copy for one event, at
    /// each event that `t.wants`: choosing it is the yes and uses the copy, and a copy left alone waits
    /// for a later event. `t` asks nothing. One that moves the card wants `Fired::lies`. `when`: `Gain`,
    /// with `on_gain` in the row in `RUNS`, or `LeavesPlay`, with `leaves` (Scheme, Herbalist). List `t`
    /// as `each`.
    pub(crate) fn once_this_turn<L>(&mut self, owner: Player, when: When, t: L)
    where
        L: Later<C> + EachTime + Into<Frame>,
    {
        debug_assert!(matches!(when, When::Gain | When::LeavesPlay), "one event has one window at {when:?}");
        self.steps.defer_this_turn(owner, when, Policy::CHOSEN, Some(t.into()));
    }

    /// `once_this_turn`, for a `t` that needs its own card, `Fired::me` (Cargo Ship). It does not keep
    /// the card in play: what `t` sets up does (`keep_group`).
    #[allow(dead_code, reason = "Cargo Ship's unit; `Kingdom::shares_bound` counts a Duration's `each` too")]
    pub(crate) fn once_this_turn_for<L>(&mut self, me: Me, when: When, t: L)
    where
        L: Later<C> + EachTime + Into<Frame>,
    {
        debug_assert!(matches!(when, When::Gain | When::LeavesPlay), "one event has one window at {when:?}");
        self.steps.defer(me, when, Policy::CHOSEN, Some(t.into()));
    }

    /// For the rest of this turn, run `t` for `owner` after every `Gain`, `Trash` or `Discard` of
    /// `owner`'s that `t.wants`, once for each registration made before the event (Haggler,
    /// Collection). A hook's registrations enter the table before its planned steps run, so
    /// `p.trash(..); p.each_time(..)` in one hook hears that very trash: a card that hears only
    /// later events registers in a `then` written after the step. Two discards open no window and
    /// are not heard: cards discarded from set aside (`Step::DiscardAside`) and those of Clean-up.
    /// The row in `RUNS` needs `on_gain` or `on_trash`. No card is kept in play, and one that
    /// leaves play loses nothing. `t` is
    /// mandatory; an effect the player may decline asks in its own hook. List `t` as `each` in
    /// `frames!`. `Fired::moved` is the card, and `Fired::bought` whether `owner` bought it.
    pub(crate) fn each_time<L>(&mut self, owner: Player, when: When, t: L)
    where
        L: Later<C> + EachTime + Into<Frame>,
    {
        debug_assert!(marks_counted(when), "the stack bound counts no marks at {when:?}");
        self.steps.defer_this_turn(owner, when, Policy::EACH_TIME, Some(t.into()));
    }
}

/// What repeats a play, and whether the plays it adds keep what they set up for a later turn.
///
/// A card that was itself played where it lies (a Supply Throne Room that Band of Misfits played), or
/// again after it had left play, is not in play: no card in play repeated the plays, so nothing keeps
/// the played card, the Band of Misfits is discarded at that turn's Clean-up (Q-0020, answered B by the
/// user), and the plays after the first lose what they set up for a later turn (the
/// supplied page on the February 2025 errata: a repeated Duration's later part is lost when the card
/// that repeated it is not in play at the end of the turn; applying it here is a reading). This match
/// is the one place both are decided.
fn repeats(by: Option<Me>) -> (Option<PlayRef>, bool) {
    match by.map(|m| (m.host, m.this())) {
        Some((host, This::InPlay)) => (Some(host), true),
        Some((_, This::Gone | This::Supply | This::Aside)) => (None, false),
        None => (None, true),
    }
}

/// The steps that play a card: only for a card that declares `PlaysCards` (and the engine).
///
/// Which verb. A card that enters play, from wherever it lies: `play`. The card of a play again:
/// `replay`. A card that stays where it lies: `play_supply`, `play_aside`. For the cards still to
/// come:
/// - Golem: `reveal_top`, then `play` of each from `Loc::Aside`. The second waits face up while the
///   first resolves, and that one may use the open group: its unit gives the two a place of their
///   own first;
/// - Prince: `play` from `Loc::Waiting` of its group at the start of a turn, `by` itself;
/// - Scepter: `replay` of a card still in play that was played this turn; its unit needs a pick
///   that gives a `PlayId` of a card in play, which may have settled (`Zones::settle`);
/// - Captain: `play_supply`. Necromancer: `play_supply`'s step with a word of its own in the log
///   (`view::Play`), since its card lies in the trash;
/// - Citadel, Daimyo, Flagship: `replay` of `Fired::play` in the `ActionResolved` window, `by`
///   `None` for Citadel, which is no card in play.
impl<'a, C: PlaysCards> Plan<'a, C> {
    /// Plays `card` from `from` `times` times in a row: one play each, each resolved completely
    /// before the next (Dominion2nd p.14). `by`: the card that plays it keeps the
    /// played card (`Zones::keep`), so it leaves play no earlier than that card (G2). A card that
    /// plays another without staying for it (Vassal) passes `None`. When `by` is not in play
    /// itself, see `repeats`.
    ///
    /// `from`: the hand, the discard pile, the trash, the open group (`Loc::Aside`), the top of the
    /// deck (`Loc::Deck`), or the cards this hook looks at there (`Loc::DeckTop(owner, looked)`),
    /// which the played card leaves. Nothing happens when the card is not there. `after` runs once
    /// every play and its windows are over, with the play in `Outcome::play`.
    pub(crate) fn play(&mut self, owner: Player, card: Slot, from: Loc, by: Option<Me>, times: u8) -> Did<'_, 'a, C> {
        let (by, repeats_last) = repeats(by);
        self.step(Step::Play { owner, card, from, by, times, repeats_last })
    }

    /// Plays the card of `target` again, whether or not it is still in play: a card that needs it
    /// there asks `PlayId::in_play` first (Royal Carriage). `by`: the card that repeats it and stays
    /// for it, `None` when what repeats is no card (Citadel). In a window about the play, the
    /// window opens again afterwards. A play that is over (`Outcome::play`; Specialist) gets a
    /// window of its own again.
    pub(crate) fn replay(&mut self, target: PlayId, by: Option<Me>) -> Did<'_, 'a, C> {
        let (by, lasts) = repeats(by);
        self.step(Step::Replay { target, by, lasts })
    }

    /// Band of Misfits and Overlord: plays the top card of `card`'s Supply pile and leaves it there, one play
    /// of `card` with `me`'s record as its host. `me` leaves play no earlier than the followed
    /// card would have.
    pub(crate) fn play_supply(&mut self, card: Slot, me: Me) -> Did<'_, 'a, C> {
        self.step(Step::PlaySupply { card, me })
    }

    /// Plays `card`, set aside for the game, as `me`'s instructions: Way of the Mouse's card in
    /// place of the played card's, or an Estate's inherited card. `card` does not move.
    pub(crate) fn play_aside(&mut self, me: Me, card: Slot) -> Did<'_, 'a, C> {
        self.step(Step::PlayAside { me, card })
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
/// Here, beside `Selection`, because it is the only place a `Selection` is made (A2). It needs a
/// `Steps`, which only the engine can make, so card code cannot call it to make a second one.
pub(crate) fn pick_answer<C, P: Selects<C>>(
    p: P,
    s: &mut State,
    steps: &mut Steps,
    c: crate::decision::Choice,
) -> Result<Answered, crate::decision::Illegal> {
    let spec = p.set(s);
    if !crate::frame::apply_pick::<C, P>(&p, s, c)? {
        return Ok(Answered::Stays);
    }
    let count = s.selected_count(p.subject());
    steps.closed_set(count as u16, || {
        let admitted = s.kinds.slots().filter(|&k| p.allows(s, k)).map(|k| s.zones.count(spec.from, k) as u16).sum();
        (spec.min as u16).min(admitted)
    });
    let _spent = p.take(Hook::new(&*s, steps), Selection { from: spec.from, count });
    Ok(Answered::Done)
}

/// Whether `Kingdom::stack_bound` counts the marks a window at `when` keeps below it.
fn marks_counted(when: When) -> bool {
    matches!(when, When::Gain | When::Trash | When::Discard | When::BuyPhaseEnd | When::LeavesPlay)
}

/// A pause struct listed as `each`: setup counts it against `state::EACH_TIME_CAP`.
pub(crate) trait EachTime {}

/// Declares a card's pause structs. Generates:
/// - a reference to `Impl::<Card>`, so a card left out of the registry does not compile;
/// - `enum Frame` with one variant per struct;
/// - `impl From<Struct> for frame::Frame` for each, so `Plan::ask`, `pick`, `then`, `after` and the
///   deferrals accept only listed structs;
/// - `impl Paused for Frame`, dispatching each entry by its tag (`ask`, `pick`, `then`,
///   `after`, `later`, and `each` for a `later` that `Plan::each_time` registers) through the pause trait
///   implemented for this card, with `DecisionKind` = (card id, position in this list);
/// - for each `later` struct, a check that it is zero-sized (B4).
macro_rules! frames {
    ($card:ident => enum $F:ident { $( $how:ident $V:ident($T:ty) ),* $(,)? }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum $F { $( $V($T) ),* }

        const _: $crate::cards::Impl = $crate::cards::Impl::$card;

        $(
            impl ::core::convert::From<$T> for $crate::frame::Frame {
                fn from(x: $T) -> Self {
                    $F::$V(x).into()
                }
            }
            $crate::card::frames!(@size $how $T);
        )*

        impl $F {
            pub(crate) const FRAMES: u8 = 0 $( + $crate::card::frames!(@one $how) )*;

            /// The `later` structs in this list: the distinct later effects one player can
            /// register through this card, which setup's pending bound sums.
            pub(crate) const LATER_FRAMES: usize = 0 $( + $crate::card::frames!(@is_later $how) )*;

            /// Those of them that act each time (`Plan::each_time`).
            pub(crate) const EACH_FRAMES: usize = 0 $( + $crate::card::frames!(@is_each $how) )*;

            #[allow(unused_mut, unused_assignments, unreachable_code)]
            #[allow(
                unused_variables,
                dead_code,
                reason = "only a frame that asks or picks reads its index, and an empty list has no variant to count"
            )]
            fn step_index(&self) -> u8 {
                let mut i = 0u8;
                $(
                    if matches!(self, $F::$V(_)) { return i; }
                    i += 1;
                )*
                unreachable!()
            }
        }

        #[allow(unused_variables, reason = "each dispatch arm reads only what its tag needs, and an empty list has no arm")]
        impl $crate::frame::Paused for $F {
            fn asking(&self, s: &$crate::state::State) -> Option<$crate::frame::Asking> {
                match *self {
                    $( $F::$V(x) => $crate::card::frames!(@asking $how x (self.step_index()), $card), )*
                }
            }

            fn legal(&self, s: &$crate::state::State, out: &mut $crate::decision::Legal) {
                match *self {
                    $( $F::$V(x) => $crate::card::frames!(@legal $how x s out $card), )*
                }
            }

            fn answer(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                c: $crate::decision::Choice,
            ) -> Result<$crate::frame::Answered, $crate::decision::Illegal> {
                match self {
                    $( $F::$V(x) => $crate::card::frames!(@answer $how x s steps c $card), )*
                }
            }

            fn proceed(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                _chance: &mut dyn $crate::chance::Chance,
            ) {
                match self {
                    $( $F::$V(x) => $crate::card::frames!(@proceed $how x s steps $card), )*
                }
            }

            fn deliver(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, d: $crate::frame::Delivery) {
                match self {
                    $( $F::$V(x) => $crate::card::frames!(@deliver $how x s steps d $card), )*
                }
            }

            fn wants(&self, s: &$crate::state::State, f: &$crate::card::Fired) -> bool {
                match *self {
                    $( $F::$V(x) => $crate::card::frames!(@wants $how x s f $card), )*
                }
            }

            fn is_after(&self) -> bool {
                match *self {
                    $( $F::$V(_) => $crate::card::frames!(@is_after $how), )*
                }
            }

            fn is_pick(&self) -> bool {
                match *self {
                    $( $F::$V(_) => $crate::card::frames!(@is_pick $how), )*
                }
            }
        }

        #[allow(unused_variables, reason = "an empty list has no arm that reads the visitor")]
        impl $crate::frame::Holds for $F {
            fn hidden(&mut self, v: &mut dyn $crate::frame::Hidden) {
                match *self {
                    $( $F::$V(ref mut x) => $crate::frame::Holds::hidden(x, v), )*
                }
            }
        }
    };

    (@one $how:ident) => { 1 };
    (@is_after after) => { true };
    (@is_after $how:ident) => { false };
    (@is_later later) => { 1 };
    (@is_later each) => { 1 };
    (@is_later $how:ident) => { 0 };
    (@is_each each) => { 1 };
    (@is_each $how:ident) => { 0 };
    (@is_pick pick) => { true };
    (@is_pick $how:ident) => { false };

    (@size later $T:ty) => {
        const _: () = assert!(
            ::core::mem::size_of::<$T>() == 0,
            "a `later` frame carries nothing of its own; it takes its player from `Fired::player`"
        );
    };
    (@size each $T:ty) => {
        impl $crate::card::EachTime for $T {}
        $crate::card::frames!(@size later $T);
    };
    (@size $how:ident $T:ty) => {};
    (@asking ask $x:ident $step:expr, $card:ident) => {
        Some($crate::frame::Asking {
            subject: $crate::decision::Decide::<$crate::cards::$card>::subject(&$x),
            kind: $crate::frame::card_kind(<$crate::cards::$card as $crate::card::Behavior>::ID, $step),
        })
    };
    (@asking pick $x:ident $step:expr, $card:ident) => {
        Some($crate::frame::Asking {
            subject: $crate::decision::Selects::<$crate::cards::$card>::subject(&$x),
            kind: $crate::frame::card_kind(<$crate::cards::$card as $crate::card::Behavior>::ID, $step),
        })
    };
    (@asking $how:ident $x:ident $step:expr, $card:ident) => { None };
    (@legal ask $x:ident $s:ident $out:ident $card:ident) => {
        $crate::decision::legal_of::<$crate::cards::$card, _>(&$x, $s, $out)
    };
    (@legal pick $x:ident $s:ident $out:ident $card:ident) => {
        $crate::frame::pick_legal::<$crate::cards::$card, _>(&$x, $s, $out)
    };
    (@legal $how:ident $x:ident $s:ident $out:ident $card:ident) => { () };
    (@answer ask $x:ident $s:ident $steps:ident $c:ident $card:ident) => {
        $crate::decision::answer::<$crate::cards::$card, _>($x, $crate::card::Hook::new(&*$s, $steps), $c)
            .map(|()| $crate::frame::Answered::Done)
    };
    (@answer pick $x:ident $s:ident $steps:ident $c:ident $card:ident) => {
        $crate::card::pick_answer::<$crate::cards::$card, _>($x, $s, $steps, $c)
    };
    (@answer $how:ident $x:ident $s:ident $steps:ident $c:ident $card:ident) => {
        Err($crate::decision::Illegal::NotOffered($c))
    };
    (@proceed then $x:ident $s:ident $steps:ident $card:ident) => {
        $crate::decision::Then::<$crate::cards::$card>::resume($x, $crate::card::Hook::new(&*$s, $steps))
    };
    (@proceed $how:ident $x:ident $s:ident $steps:ident $card:ident) => {
        unreachable!("ask and pick frames are answered; after and later frames are delivered to")
    };
    (@deliver after $x:ident $s:ident $steps:ident $d:ident $card:ident) => {
        $crate::decision::After::<$crate::cards::$card>::resume($x, $crate::card::Hook::new($s, $steps), $d.outcome())
    };
    (@deliver later $x:ident $s:ident $steps:ident $d:ident $card:ident) => {
        $crate::decision::Later::<$crate::cards::$card>::resume($x, $crate::card::Hook::new($s, $steps), $d.fired())
    };
    (@deliver each $($rest:tt)*) => { $crate::card::frames!(@deliver later $($rest)*) };
    (@deliver $how:ident $x:ident $s:ident $steps:ident $d:ident $card:ident) => {
        unreachable!("only after and later frames receive a delivery")
    };
    (@wants later $x:ident $s:ident $f:ident $card:ident) => {
        $crate::decision::Later::<$crate::cards::$card>::wants(&$x, $s, $f)
    };
    (@wants each $($rest:tt)*) => { $crate::card::frames!(@wants later $($rest)*) };
    (@wants $how:ident $x:ident $s:ident $f:ident $card:ident) => { true };
}
pub(crate) use frames;

/// The registry. `build.rs` writes the one call from the files under `cards/`. Generates `Impl`
/// and the dispatch from a kind to its hooks. Each dispatch takes a `Steps`, so only
/// the engine can run a hook through it.
macro_rules! registry {
    ($( $Name:ident => $($seg:ident)::+ ),* $(,)?) => {
        /// Every implemented card, landscape, and component.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum Impl { $( $Name ),* }

        $( pub(crate) use $($seg)::+ :: $Name; )*

        impl Impl {
            pub(crate) fn of(id: $crate::ids::CardId) -> Option<Impl> {
                $( if id == <$Name as $crate::card::Behavior>::ID { return Some(Impl::$Name); } )*
                None
            }

            #[expect(dead_code, reason = "no caller; a candidate for deletion if the next unit that touches the registry does not need it")]
            pub(crate) fn id(self) -> $crate::ids::CardId {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::ID ),* }
            }

            #[expect(dead_code, reason = "no caller; a candidate for deletion if the next unit that touches the registry does not need it")]
            pub(crate) fn has_play(self) -> bool {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::PLAY.is_some() ),* }
            }

            /// Runs the kind's `PLAY` hook with `me`. `false` when it has none.
            pub(crate) fn play(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, me: $crate::card::Me) -> bool {
                match self {
                    $( Impl::$Name => match <$Name as $crate::card::Behavior>::PLAY {
                        Some(f) => { f($crate::card::Hook::new(s, steps), me); true }
                        None => false,
                    } ),*
                }
            }

            /// Runs the kind's `GROUP` hook for `group`. `false` when it has none.
            pub(crate) fn group(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, group: $crate::zones::Group) -> bool {
                match self {
                    $( Impl::$Name => match <$Name as $crate::card::Behavior>::GROUP {
                        Some(f) => { f($crate::card::Hook::new(s, steps), group); true }
                        None => false,
                    } ),*
                }
            }

            /// Runs the kind's `WAY` hook in place of the played card's instructions.
            pub(crate) fn way(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, me: $crate::card::Me) -> bool {
                match self {
                    $( Impl::$Name => match <$Name as $crate::card::Behavior>::WAY {
                        Some(f) => { f($crate::card::Hook::new(s, steps), me); true }
                        None => false,
                    } ),*
                }
            }

            pub(crate) fn buy(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, p: $crate::ids::Player) -> bool {
                match self {
                    $( Impl::$Name => match <$Name as $crate::card::Behavior>::BUY {
                        Some(f) => { f($crate::card::Hook::new(s, steps), p); true }
                        None => false,
                    } ),*
                }
            }

            /// Whether the card has a way of its own to be paid for (`Behavior::PRICE`), and whether `p`
            /// can pay so.
            pub(crate) fn is_priced(self) -> bool {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::PRICE.is_some() ),* }
            }

            pub(crate) fn has_price(self, s: &$crate::state::State, p: $crate::ids::Player) -> bool {
                match self {
                    $( Impl::$Name => <$Name as $crate::card::Behavior>::PRICE.is_some_and(|x| (x.can)(s, p)) ),*
                }
            }

            pub(crate) fn pay(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, p: $crate::ids::Player) {
                match self {
                    $( Impl::$Name => if let Some(x) = <$Name as $crate::card::Behavior>::PRICE {
                        (x.pay)($crate::card::Hook::new(s, steps), p)
                    } ),*
                }
            }

            pub(crate) fn receive(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, p: $crate::ids::Player) -> bool {
                match self {
                    $( Impl::$Name => match <$Name as $crate::card::Behavior>::RECEIVE {
                        Some(f) => { f($crate::card::Hook::new(s, steps), p); true }
                        None => false,
                    } ),*
                }
            }

            /// The `i`-th trigger, without its hook, for a window's candidate list.
            pub(crate) fn trigger(self, i: usize) -> Option<$crate::card::TriggerSpec> {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::TRIGGERS.get(i).map(|t| t.spec()) ),* }
            }

            /// Whether a trigger of the kind stays where it is when it is chosen (`Live::stays`).
            pub(crate) fn stays(self) -> bool {
                (0..).map_while(|i| self.trigger(i)).any(|t| t.live.stays())
            }

            /// Whether the event `f` builds concerns the kind's triggers (`Behavior::WANTS`).
            pub(crate) fn wants(self, s: &$crate::state::State, f: impl FnOnce() -> $crate::card::Fired) -> bool {
                let wants = match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::WANTS ),* };
                wants.is_none_or(|w| w(s, &f()))
            }

            /// Runs the `i`-th trigger's hook.
            pub(crate) fn fire(self, i: usize, s: &$crate::state::State, steps: &mut $crate::frame::Steps, f: $crate::card::Fired) {
                match self {
                    $( Impl::$Name => {
                        let t = &<$Name as $crate::card::Behavior>::TRIGGERS[i];
                        (t.fire)($crate::card::Hook::new(s, steps), f)
                    } ),*
                }
            }

            pub(crate) fn autoplay(self) -> $crate::card::Autoplay {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::AUTOPLAY ),* }
            }

            pub(crate) fn keep_until_cleanup(self) -> bool {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::KEEP_UNTIL_CLEANUP ),* }
            }

            pub(crate) fn scores_on_mat(self) -> bool {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::SCORES_ON_MAT ),* }
            }

            pub(crate) fn once_per_game(self) -> bool {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::ONCE_PER_GAME ),* }
            }

            pub(crate) fn once_per_turn(self) -> bool {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::ONCE_PER_TURN ),* }
            }

            pub(crate) fn gained_to(self) -> $crate::turn::GainTo {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::GAINED_TO ),* }
            }

            pub(crate) fn trait_rule(self) -> Option<$crate::card::TraitRule> {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::TRAIT ),* }
            }

            pub(crate) fn score(self) -> Option<$crate::card::ScoreFn> {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::SCORE ),* }
            }

            /// Whether the card declares `PlaysCards` (B7): read from the declaration, which the
            /// compiler requires of every card whose hooks play a card.
            pub(crate) fn plays_cards(self) -> bool {
                use $crate::card::{Declared as _, Undeclared as _};
                match self { $( Impl::$Name => (&$crate::card::Probe::<$Name>::NEW).plays_cards() ),* }
            }

            pub(crate) fn companions(self) -> &'static [$crate::card::Companion] {
                match self { $( Impl::$Name => <$Name as $crate::card::Behavior>::COMPANIONS ),* }
            }

            /// The structs in the card's `frames!` list.
            pub(crate) fn frames(self) -> u8 {
                match self { $( Impl::$Name => $($seg)::+ :: Frame::FRAMES ),* }
            }

            /// The `later` structs in the card's `frames!` list.
            pub(crate) fn later_frames(self) -> usize {
                match self { $( Impl::$Name => $($seg)::+ :: Frame::LATER_FRAMES ),* }
            }

            /// The `each` structs in the card's `frames!` list.
            pub(crate) fn each_frames(self) -> usize {
                match self { $( Impl::$Name => $($seg)::+ :: Frame::EACH_FRAMES ),* }
            }
        }
    };
}
pub(crate) use registry;

/// One group of `Frame`'s cards. `build.rs` writes the calls, and says why there are groups.
macro_rules! frame_group {
    ($Group:ident; $( $Name:ident => $($seg:ident)::+ ),* $(,)?) => {
        /// One variant per implemented card of the group, holding that card's pause enum.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) enum $Group { $( $Name($($seg)::+ :: Frame) ),* }

        impl $Group {
            /// The card whose pause this is: names a pending effect in a window (B2).
            pub(crate) fn card_id(&self) -> $crate::ids::CardId {
                match self { $( $Group::$Name(_) => <$Name as $crate::card::Behavior>::ID ),* }
            }
        }

        $(
            impl ::core::convert::From<$($seg)::+ :: Frame> for Frame {
                fn from(f: $($seg)::+ :: Frame) -> Frame {
                    Frame::$Group($Group::$Name(f))
                }
            }
        )*

        impl $crate::frame::Paused for $Group {
            fn asking(&self, s: &$crate::state::State) -> Option<$crate::frame::Asking> {
                match self { $( $Group::$Name(f) => f.asking(s) ),* }
            }
            fn legal(&self, s: &$crate::state::State, out: &mut $crate::decision::Legal) {
                match self { $( $Group::$Name(f) => f.legal(s, out) ),* }
            }
            fn answer(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                c: $crate::decision::Choice,
            ) -> Result<$crate::frame::Answered, $crate::decision::Illegal> {
                match self { $( $Group::$Name(f) => f.answer(s, steps, c) ),* }
            }
            fn proceed(
                self,
                s: &mut $crate::state::State,
                steps: &mut $crate::frame::Steps,
                chance: &mut dyn $crate::chance::Chance,
            ) {
                match self { $( $Group::$Name(f) => f.proceed(s, steps, chance) ),* }
            }
            fn deliver(self, s: &$crate::state::State, steps: &mut $crate::frame::Steps, d: $crate::frame::Delivery) {
                match self { $( $Group::$Name(f) => f.deliver(s, steps, d) ),* }
            }
            fn wants(&self, s: &$crate::state::State, fired: &$crate::card::Fired) -> bool {
                match self { $( $Group::$Name(f) => f.wants(s, fired) ),* }
            }
            fn is_after(&self) -> bool {
                match self { $( $Group::$Name(f) => f.is_after() ),* }
            }
            fn is_pick(&self) -> bool {
                match self { $( $Group::$Name(f) => f.is_pick() ),* }
            }
        }

        impl $crate::frame::Holds for $Group {
            fn hidden(&mut self, v: &mut dyn $crate::frame::Hidden) {
                match self { $( $Group::$Name(f) => $crate::frame::Holds::hidden(f, v) ),* }
            }
        }
    };
}
pub(crate) use frame_group;

/// Declares what a pause struct holds (`frame::Holds`). Every field is named once: in the first
/// list when its type tells every player the same thing (`frame::Public`); in `cards` when it
/// names a card, or depends on one, that every player knows; in `drawn` (`field: owner, types`)
/// when it is the card that the player in the `owner` field just drew, which has one of `types`.
/// The pattern names every field, so a field added later does not compile until it is declared
/// here. Each `cards` and `drawn` field has a row in the design document's table.
macro_rules! holds {
    ($T:ident { $($f:ident),* $(,)? }
        $(cards { $($c:ident),* $(,)? })?
        $(drawn { $($d:ident : $o:ident, $t:expr);* $(;)? })?) => {
        #[allow(unused_variables, reason = "a struct with no `drawn` field never reads the visitor")]
        impl $crate::frame::Holds for $T {
            fn hidden(&mut self, v: &mut dyn $crate::frame::Hidden) {
                let $T { $($f,)* $($($c: _,)*)? $($($d,)*)? } = self;
                $( $crate::frame::public($f, v); )*
                $($( v.drawn(*$o, $t, $d); )*)?
            }
        }
    };
}
pub(crate) use holds;

/// The attack that the ten Knights share (Dominion-Rules-DarkAges p.7), for the file of one of them:
/// `Hit`, for `Plan::attack_others`, and `TrashOne`, which the card lists second in its `frames!`.
/// `first`: a set the victim picks before the cards are shown (Sir Michael).
macro_rules! knight {
    ($card:ident $(, first $First:ident)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) struct Hit;

        impl Victim<$card> for Hit {
            /// The discard is written after the ask, so it runs whether or not the ask had a choice.
            fn hit(self, h: Hook<'_, $card>, attacker: Me, victim: Player) {
                $( let first = $First::of(h.hand_size(victim), victim); )?
                let mut p = h.plan();
                $( if let Some(first) = first {
                    let first: $First = first;
                    p.pick(first);
                } )?
                p.reveal_top(victim, 2);
                p.ask(TrashOne { victim, attacker });
                p.discard_aside(victim);
            }
        }

        /// The victim trashes one of the cards shown that costs three to six. Is it a Knight, the
        /// one played goes too, once the other card is discarded.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub(crate) struct TrashOne {
            victim: Player,
            attacker: Me,
        }

        impl Decide<$card> for TrashOne {
            type Answer = Slot;

            fn subject(&self) -> Player {
                self.victim
            }

            fn among(&self, _s: &State) -> Among {
                Among::zone(Loc::Aside(self.victim))
            }

            /// A cost with a Potion or Debt is none of these.
            fn allows(&self, s: &State, card: Slot) -> bool {
                let cost = s.cost_of(card);
                Cost::coins(3).le(cost) && cost.le(Cost::coins(6))
            }

            fn resume(self, h: Hook<'_, $card>, card: Slot) {
                let knight = h.state().types_of(card).has(Types::KNIGHT);
                let mut p = h.plan();
                p.trash(self.victim, card, Loc::Aside(self.victim));
                if knight {
                    p.discard_aside(self.victim);
                    p.trash_this(self.attacker);
                }
            }
        }

        $crate::card::holds!(Hit {});
        $crate::card::holds!(TrashOne { victim, attacker });
    };
}
pub(crate) use knight;

/// What a card module imports.
pub(crate) mod prelude {
    pub(crate) use crate::card::{
        frames, holds, knight, Autoplay, Behavior, BuyFn, Companion, EachOther, Fired, GroupFn, Hook, Live, Me, PlayFn,
        PlayId, PlaysCards, Price, ReceiveFn, ScoreFn, Selection, Spent, TraitRule, Trigger, Victim, WantsFn,
    };
    pub(crate) use crate::decision::{modes, After, Among, Decide, Later, Selects, SetSpec, Then, Turned};
    pub(crate) use crate::ids::{id, Artifact, Boon, CardId, Cost, Held, Player, Slot, StateCard, Types};
    pub(crate) use crate::state::State;
    pub(crate) use crate::turn::{Flag, GainTo, Outcome, Phase, TakeTo, TurnKind, When};
    pub(crate) use crate::zones::{Group, Loc};
}

#[cfg(test)]
mod tests {
    use crate::cards::Impl;

    /// B7: the registry reads the `PlaysCards` declaration, which the compiler requires of every
    /// card that plays a card. Exactly the declaring cards answer true.
    #[test]
    fn registry_reads_the_plays_cards_declaration() {
        let declared = [
            Impl::ThroneRoom,
            Impl::Vassal,
            Impl::BandOfMisfits,
            Impl::Overlord,
            Impl::RoyalCarriage,
            Impl::WayOfTheMouse,
            Impl::FirstMate,
            Impl::KingsCache,
            Impl::KingsCourt,
            Impl::Estate,
            Impl::Shop,
            Impl::Courier,
        ];
        for i in declared {
            assert!(i.plays_cards(), "{i:?} declares PlaysCards");
        }
        for i in [Impl::Village, Impl::Smithy, Impl::Militia, Impl::Caravan, Impl::TheSunsGift] {
            assert!(!i.plays_cards(), "{i:?} declares nothing");
        }
    }
}
