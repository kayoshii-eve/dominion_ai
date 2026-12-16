//! The turn structure, the engine's steps and decisions, extra turns, and turn control.
//!
//! The engine's frames are the same kind of data as card frames and pair with their answers the
//! same way (`Decide`). Only engine code can push them: `Plan::engine` is hidden from `cards/`,
//! and they are `Decide<Engine>`, a brand card code cannot name.
//!
//! The turn as a numbered procedure, with every window, is `docs/rules/turn-structure.md`.

use crate::card::{Fired, Hook, Me, PlaysCards};
use crate::chance::Chance;
use crate::decision::{Among, Answer, Choice, Decide, Illegal, Legal, Place};
use crate::frame::{Answered, Asking, Paused, Steps};
use crate::ids::{Boon, Hex, Player, Slot, StateCard};
use crate::state::{Inline, State};
use crate::zones::{Loc, PlayRef};

/// The brand of the turn structure's own hooks and pauses. Hidden from `cards/`.
pub(in crate::kernel) struct Engine;

impl PlaysCards for Engine {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Phase {
    #[default]
    Start,
    Action,
    /// Playing Treasures, before the first buy (Dominion2nd p.5; no Treasures after buying an
    /// Event either, Dominion-Adventures-Rules p.5). Separate from buying, so that within one
    /// decision `Choice::Card(Silver)` means one thing.
    Treasure,
    Buy,
    /// After Buy, before Clean-up (Dominion-Nocturne-Rules p.3).
    Night,
    Cleanup,
}

/// Timings that collect triggers and pending effects.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum When {
    #[default]
    StartOfTurn,
    /// Another player played an Attack: the window opens ahead of that Attack's effects
    /// (Dominion2nd p.13).
    AttackPlayed,
    /// A card was played: after it entered play, before its instructions (Merchant's Silver).
    Played,
    /// An Action has finished resolving and remains in play (Royal Carriage,
    /// Dominion-Adventures-Rules p.14).
    ActionResolved,
    /// The Buy phase starts: when the Action phase ends, before the first Treasure decision.
    /// Deluded and Envious take hold here (Dominion-Nocturne-Rules p.10, Dominion2nd p.5).
    BuyPhaseStart,
    Gain,
    Trash,
    Discard,
    Shuffle,
    CleanupStart,
    /// After the Clean-up draw and before this turn's pending effects expire (The River's Gift,
    /// Dominion-Nocturne-Rules p.11).
    TurnEnd,
}

/// Something that can put an effect into a window (B2). Each is named in a decision by its
/// card number (`State::source_id`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Source {
    /// A card in a zone: a Reaction in hand, a Reserve card on the Tavern mat, a card in play.
    Card(Slot),
    /// A landscape by its index in `Landscapes::ids` (Tomb; later Projects, Allies).
    Landscape(u8),
    /// A State a player holds (Deluded, Envious).
    State(StateCard),
    /// A pending effect, by its index in `State::pending`. Shown in a decision as the card that
    /// registered it, which may be a kind, a Boon, a landscape or a State (B2).
    Pending(u8),
}

/// What a window is about, beside its timing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum About {
    #[default]
    Nothing,
    /// A play: the Attack for Moat, the resolved Action for Royal Carriage, the played card for
    /// Merchant.
    Play(PlayRef),
    /// The card a gain, trash or discard moved, by kind (Tomb, later Watchtower and Trader).
    Moved(Slot),
}

/// What a step did, delivered to an `After` continuation (B10). `moved` counts the cards the
/// step moved (0 when the card had already left its source); `card` is the last card moved.
/// Hidden from the other player when the move was: the outcome lives only for the instant
/// between the step and its continuation, never at a decision point (design document F6).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) moved: u8,
    pub(crate) card: Option<Slot>,
}

/// Flags of the turn in progress (B5). Read by card code through `State::turn_has`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Flag {
    /// An Outpost was played this turn (Seaside2nd p.5).
    OutpostPlayed,
    /// Deluded took hold at the start of this Buy phase: no Action may be bought.
    NoActionBuys,
    /// Envious took hold at the start of this Buy phase: Silver's and Gold's coin output drops
    /// to one each.
    EnviousTreasure,
}

impl Flag {
    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The turn in progress.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Turn {
    pub(crate) player: Player,
    /// Who makes `player`'s decisions this turn. `player` except in a possessed turn.
    pub(crate) controller: Player,
    pub(crate) kind: TurnKind,
    pub(crate) phase: Phase,
    pub(crate) actions: u8,
    pub(crate) buys: u8,
    pub(crate) coins: u16,
    pub(crate) potions: u8,
    /// Something was bought: no more Treasures this turn.
    pub(crate) bought: bool,
    /// Cards drawn in this turn's Clean-up. 5, or 3 after Outpost.
    pub(crate) cleanup_draw: u8,
    pub(crate) flags: u8,
    pub(crate) previous_was_mine: bool,
    /// Plays this turn per kind (Merchant's first Silver), counted with `Counts::bump`. Cleared
    /// at the start of each turn.
    pub(crate) played: crate::zones::Counts,
    pub(crate) number: u16,
}

impl Turn {
    pub(crate) fn has(&self, f: Flag) -> bool {
        self.flags & f.bit() != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum TurnKind {
    #[default]
    Normal,
    Outpost,
    /// Possessed by the other player: the possessor decides, gains go to the possessor's discard
    /// pile, trashed cards of the possessed player are set aside until after Clean-up
    /// (Dominion-Alchemy-Rules p.5). With two players the possessor is implied.
    Possessed,
}

/// Extra turns waiting, in the order they will be taken. They run after the current turn is
/// completely over (Dominion-Alchemy-Rules p.5).
///
/// During a turn, `ExtraTurn` steps only count into `this_turn`. When the turn is over its
/// extra turns join the end of `queue`: the turn player's Outpost turn first, then the other
/// player's possessed turns, because an Outpost and a Possession played in one turn give the
/// Outpost turn first (Dominion-Alchemy-Rules p.5). Turns queued in different turns are taken
/// in the order they were queued: an assumption (Q-0011). An entry joins the last one when
/// player and kind match, which keeps the order.
///
/// Capacity 4. With Outpost and Possession, the only M1 cards that give extra turns, the queue
/// never holds more than 3 entries: a search over every turn sequence up to 30 turns finds 3 as
/// the longest (design document, capacity table). If an entry would still not fit, the turn
/// joins the last entry with the same player and kind, which keeps the count and changes only
/// the order; if there is none, `dropped` counts it and the turn is not taken. Nothing panics.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ExtraTurns {
    pub(crate) queue: Inline<ExtraTurn, 4>,
    pub(crate) this_turn: ThisTurn,
    pub(crate) dropped: u8,
}

/// `count` turns of `kind` for `player`, in a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ExtraTurn {
    pub(crate) player: Player,
    pub(crate) kind: TurnKind,
    pub(crate) count: u8,
}

/// The extra turns the turn in progress has earned so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ThisTurn {
    /// An Outpost turn for the turn player (at most one: only the first Outpost works).
    pub(crate) outpost: bool,
    /// Possessed turns for the other player, one per Possession play (cumulative, p.6).
    pub(crate) possessed: u8,
}

impl ExtraTurns {
    /// Called once the turn is over, before the next turn is chosen.
    pub(crate) fn end_turn(&mut self, player: Player) {
        todo!("append Outpost then possessed entries, joining the last matching entry; full: join the last match anywhere or count in dropped: {player:?}")
    }
}

/// Where a gain puts the card. The gain procedure may override it: a possessed player's gains
/// go to the possessor's discard pile whatever the destination (F7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GainTo {
    Discard,
    Hand,
    DeckTop,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Counter {
    Actions(u8),
    Buys(u8),
    Coins(u8),
    /// Potions to spend (`Turn::potions`).
    Potions(u8),
    /// Victory tokens for a player. The step gives them to the possessor in a possessed turn
    /// (Dominion-Alchemy-Rules p.5).
    VpTokens(Player, i8),
}

/// One step of a plan (G1). Each runs to completion, with every window it opens, before the
/// next step of the same plan starts. Closed: card code builds them only through `Plan`.
///
/// Every move names its verb, and the verb fixes who sees the card (`zones::Move`, B1). A move
/// whose card has already left its source does nothing and reports `moved: 0`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Counter(Counter),
    /// Draws `left` more cards. Pauses at a shuffle, which is a window (`When::Shuffle`).
    Draw {
        player: Player,
        left: u8,
    },
    /// Looks at the top `n` cards; they stay, known to the owner.
    Look {
        player: Player,
        n: u8,
    },
    /// Reveals one card in hand. It stays in hand, seen by both.
    Reveal {
        player: Player,
        card: Slot,
    },
    RevealHand {
        player: Player,
    },
    /// Reveals the top `n` cards of the deck into the open set-aside group, face up.
    RevealTop {
        player: Player,
        n: u8,
    },
    /// Reveals the top `n` cards of the deck; they stay.
    RevealInPlace {
        player: Player,
        n: u8,
    },
    /// Deck top to hand, shown.
    TopToHand {
        player: Player,
    },
    /// Shows the whole discard pile.
    RevealDiscard {
        player: Player,
    },
    Gain {
        player: Player,
        card: Slot,
        to: GainTo,
    },
    Trash {
        player: Player,
        card: Slot,
        from: Loc,
    },
    Discard {
        player: Player,
        card: Slot,
        from: Loc,
    },
    /// Hand to the top of the deck. Seen by the owner only.
    Topdeck {
        player: Player,
        card: Slot,
    },
    /// Hand to the top of the deck, shown to both (Bureaucrat).
    RevealTopdeck {
        player: Player,
        card: Slot,
    },
    /// Discard pile to the top of the deck: after a search (Harbinger), or a named card shown
    /// to both (`shown`, Bad Omens).
    DiscardToDeck {
        player: Player,
        card: Slot,
        shown: bool,
    },
    /// Hand to the open set-aside group, face up (Library's skipped card).
    SetAside {
        player: Player,
        card: Slot,
    },
    /// The `i`-th card from the top of the deck: discarded, or trashed. Public.
    DiscardFromDeck {
        player: Player,
        i: u8,
    },
    TrashFromDeck {
        player: Player,
        i: u8,
    },
    /// Moves a known card of kind `card` from position `at` or below up to position `at`.
    PlaceKnown {
        player: Player,
        card: Slot,
        at: u8,
    },
    /// Bulk moves: one step whatever the number of cards (B10).
    DiscardSelected {
        from: Loc,
    },
    TrashSelected {
        from: Loc,
    },
    /// The open set-aside group, or its cards that have the type whose bit index is `only`
    /// (`Types::lowest`), discarded at once.
    DiscardAside {
        player: Player,
        only: Option<u8>,
    },
    ShuffleAsideIntoDeck {
        player: Player,
    },
    DeckToDiscard {
        player: Player,
    },
    /// Plays `card` from `from`, `times` plays in a row. `by` is added to its `keeps`. The hooks
    /// that run are `State::behavior_of(card, owner)`: an owner's Estate with an inherited card
    /// runs that card's instructions (Dominion-Adventures-Rules p.17).
    Play {
        owner: Player,
        card: Slot,
        from: Loc,
        by: Option<PlayRef>,
        times: u8,
    },
    Replay {
        target: PlayRef,
        by: PlayRef,
    },
    PlaySupply {
        card: Slot,
        me: Me,
    },
    /// Way of the Mouse: plays the card put aside at setup, which does not move.
    PlayAside {
        me: Me,
    },
    Become {
        me: Me,
        card: Slot,
    },
    ToTavern(Me),
    /// Calls a Reserve card: Tavern mat to play. The engine plans it ahead of the card's `fire`,
    /// which then gets the called card's own `Me` in `Fired::me` (B2).
    Call {
        owner: Player,
        card: Slot,
    },
    ExtraTurn {
        player: Player,
        kind: TurnKind,
    },
    SetFlag(Flag),
    CleanupDraw(u8),
    ReceiveBoon {
        player: Player,
        boon: Boon,
        /// Druid's Boons stay set aside for Druid after being received.
        druid: bool,
    },
    /// Turns over the next Hex; every other player not made unaffected by the play of
    /// `attack` follows it (Dominion-Nocturne-Rules p.3).
    HexOthers {
        attack: PlayRef,
    },
    ReceiveHex {
        player: Player,
        hex: Hex,
    },
    /// Takes a side of a State; the other side of the same card goes.
    TakeState {
        player: Player,
        state: StateCard,
    },
    ReturnState {
        player: Player,
        state: StateCard,
    },
    /// Inheritance: the Supply card is set aside for the game with `player`'s Estate token.
    Inherit {
        player: Player,
        card: Slot,
    },
    Unaffected {
        player: Player,
        attack: PlayRef,
    },
}

/// The engine's frames.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum EngineFrame {
    #[default]
    Idle,
    StartTurn,
    ActionPhase(ActionPhase),
    Treasures(Treasures),
    Buys(Buys),
    Night(NightPhase),
    Cleanup,
    EndTurn,
    Window(Window),
    /// One play of `me`: the reaction window if it is an Attack (once per play), the `Played`
    /// window, the Way choice, then its instructions `follow` times (Reckless: twice, still one
    /// play, F2), then `Resolved`.
    Playing {
        me: Me,
        follow: u8,
    },
    ChooseWay(ChooseWay),
    /// After `me` resolved: the `ActionResolved` window, then the next play of a `times` play.
    Resolved {
        me: Me,
        plays_left: u8,
    },
    /// Hands `Outcome` to the `After` continuation directly below it (B10).
    Deliver(Outcome),
    Step(Step),
}

/// "Play an Action card, or stop."
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ActionPhase {
    pub(crate) player: Player,
}

impl Decide<Engine> for ActionPhase {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.player)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        todo!("None always; Some(c) if actions > 0 and c is an Action for this player now")
    }

    /// Stop ends the Action phase: the start-of-Buy-phase window opens here, before the first
    /// Treasure decision, so Envious lowers Silver and Gold (Dominion-Nocturne-Rules p.10).
    fn resume(self, h: Hook<'_, Engine>, a: Option<Slot>) {
        todo!("None: Window(BuyPhaseStart), then Treasures. Some(c): -1 Action, play c from hand, ActionPhase")
    }
}

/// The Treasure step's answer: one Treasure, every Treasure that is safe to autoplay, or stop.
/// "Play all" is the user's decision of 2026-12-16; it leaves Treasures marked `Autoplay::Unsafe`
/// in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TreasureAnswer {
    Card(Slot),
    PlayAll,
    Stop,
}

impl TreasureAnswer {
    pub(crate) const PLAY_ALL_MODE: u8 = 0;
}

impl Answer for TreasureAnswer {
    type Among = Among;

    fn each(among: Among, s: &State, f: &mut dyn FnMut(TreasureAnswer)) {
        todo!("Stop, PlayAll when a safe Treasure is in hand, then each Treasure kind")
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            TreasureAnswer::Card(c) => Choice::Card(s.id(c)),
            TreasureAnswer::PlayAll => Choice::Mode(Self::PLAY_ALL_MODE),
            TreasureAnswer::Stop => Choice::Stop,
        }
    }

    fn parse(among: Among, s: &State, c: Choice) -> Option<TreasureAnswer> {
        todo!()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Treasures {
    pub(crate) player: Player,
}

impl Decide<Engine> for Treasures {
    type Answer = TreasureAnswer;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.player)
    }

    fn resume(self, h: Hook<'_, Engine>, a: TreasureAnswer) {
        todo!("Card: play it, Treasures again. PlayAll: play each safe Treasure in Slot order. Stop: Buys")
    }
}

/// The Buy step's answer. Debt is paid off in the Buy phase, before or after buying, and paying
/// uses no Buy (Dominion-Empires-Rules p.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BuyAnswer {
    Card(Slot),
    /// A landscape by its index in `Landscapes::ids` (an Event).
    Event(u8),
    PayDebt,
    Stop,
}

impl BuyAnswer {
    pub(crate) const PAY_DEBT_MODE: u8 = 0;
}

impl Answer for BuyAnswer {
    type Among = ();

    fn each(_: (), s: &State, f: &mut dyn FnMut(BuyAnswer)) {
        todo!("Stop, PayDebt when debt and coins, then piles (not Actions under NoActionBuys) and Events not used up when no debt")
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            BuyAnswer::Card(c) => Choice::Card(s.id(c)),
            BuyAnswer::Event(i) => Choice::Card(s.landscape_id(i)),
            BuyAnswer::PayDebt => Choice::Mode(Self::PAY_DEBT_MODE),
            BuyAnswer::Stop => Choice::Stop,
        }
    }

    fn parse(_: (), s: &State, c: Choice) -> Option<BuyAnswer> {
        todo!()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Buys {
    pub(crate) player: Player,
}

impl Decide<Engine> for Buys {
    type Answer = BuyAnswer;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) {}

    /// An Event with `Behavior::ONCE_PER_GAME` is offered only while its bit in
    /// `Tokens::events_used` is clear; buying it sets the bit (Inheritance, B5).
    fn resume(self, h: Hook<'_, Engine>, a: BuyAnswer) {
        todo!()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NightPhase {
    pub(crate) player: Player,
}

impl Decide<Engine> for NightPhase {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.player)
    }

    fn resume(self, h: Hook<'_, Engine>, a: Option<Slot>) {
        todo!()
    }
}

/// A trigger window. Candidates are recomputed from the state each time the window is on top,
/// so the window stores no list that could go stale. The player picks which source resolves
/// next, even when some are mandatory (Dominion2nd p.9); same-kind sources are one choice.
/// When effects of both players wait, the turn's player resolves first (Dominion2nd p.9).
///
/// Candidates: the triggers of cards in the zones their `Live` names, listed by
/// `State::behavior_of` (an owner's Estate with an inherited Moat reacts); landscapes; the
/// States the player holds; pending entries that have a frame and `wants` the event. An entry
/// that only keeps a card in play is never a candidate.
///
/// Picking a Tavern card calls it first (`Step::Call`); picking a pending effect resolves one
/// copy and lowers its count. `Fired` is built here, at the moment of firing, and passed to the
/// trigger directly: it is never stored in a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Window {
    pub(crate) when: When,
    pub(crate) player: Player,
    pub(crate) about: About,
    /// Hand and in-play sources already used in this window, a bit per `Slot`. Assumption
    /// (Q-0005): each reaction kind in hand is offered once per window. Tavern sources are not
    /// marked: calling one moves it off the mat, so the mat count limits it and a second copy
    /// can be called in the same window (Dominion-Adventures-Rules p.5). Pending effects are not
    /// marked either: each copy resolves once and is gone. A bit set cannot overflow.
    pub(crate) used: [u8; 8],
    /// Landscape sources already used, a bit per landscape index.
    pub(crate) used_landscapes: u8,
}

impl Decide<Engine> for Window {
    type Answer = Option<Source>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) {}

    fn resume(self, h: Hook<'_, Engine>, a: Option<Source>) {
        todo!("mark used unless Tavern; Card on the Tavern: plan Call then fire with Fired::me; Pending: take one copy, resume with Fired; then this window again")
    }
}

/// "Use a Way instead of this card's instructions, or not." Stop: the card's own instructions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ChooseWay {
    pub(crate) me: Me,
}

impl Decide<Engine> for ChooseWay {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, s: &State) -> Among {
        Among { place: Place::Ways, ..Among::hand(self.me.owner()) }
    }

    /// A Way replaces the card's instructions for this play, so a Trait that follows the
    /// instructions twice does not run the Way twice (DomPlunder p.8).
    fn resume(self, h: Hook<'_, Engine>, a: Option<Slot>) {
        todo!("Some(way): run the Way's WAY hook with self.me (Way of the Mouse plans PlayAside)")
    }
}

impl Paused for EngineFrame {
    fn asking(&self, s: &State) -> Option<Asking> {
        todo!("Decide variants: Some(Asking {{ subject, kind: Turn(phase) }}); others: None")
    }

    fn legal(&self, s: &State, out: &mut Legal) {
        todo!("Decide variants: decision::legal_of")
    }

    fn answer(self, s: &mut State, steps: &mut Steps, c: Choice) -> Result<Answered, Illegal> {
        todo!("Decide variants: decision::answer")
    }

    /// The turn procedure and the steps (`docs/rules/turn-structure.md` numbers each step).
    ///
    /// StartTurn: the first entry of the extra-turn queue, else the next player's turn. Clear
    ///   `flags` and `played`. Possessed: controller = the other player, who sees what the
    ///   possessed player sees (`Vis::Owner` credits the controller). The player's host-only
    ///   pending entries are used up. Plan the start-of-turn window, then ActionPhase.
    /// Cleanup: the CleanupStart window; stay = zones.staying(hosts of pending effects); the
    ///   hand and every other in-play card to the discard pile at once, with the top drawn by
    ///   `Chance` from them (assumption Q-0004); a Reckless card returns to its pile instead
    ///   (DomPlunder p.8); kept Boons return to the Boon discard pile; draw `cleanup_draw`; the
    ///   TurnEnd window; then this turn's pending effects expire.
    /// EndTurn: a possessed player's set-aside trashed cards go to their discard pile;
    ///   `ExtraTurns::end_turn`; game end (Province pile empty, or three Supply piles empty;
    ///   Dominion2nd p.4, p.6), and no extra turn is taken after it (Dominion-Alchemy-Rules p.6);
    ///   next turn.
    /// Step::TrashSelected: every selected card moves first, then one Trash window per card
    ///   (Dominion-Rules-DarkAges p.3, p.6).
    /// Step::Gain: the destination override for a possessed gainer happens here, before the move.
    /// Step::Play: the kind whose instructions run is the card's `acts_as` when it has one, so a
    ///   second play of an Overlord through Throne Room follows the card chosen the first time
    ///   (Dominion-Empires-Rules p.10).
    /// Deliver(o): pop the `After` frame below and resume it with `o`.
    fn proceed(self, s: &mut State, steps: &mut Steps, chance: &mut dyn Chance) {
        todo!()
    }
}

impl EngineFrame {
    /// The `Fired` a pending effect or trigger receives, built when it fires.
    pub(crate) fn fired(w: &Window, source: Source, me: Option<Me>) -> Fired {
        todo!("{w:?} {source:?} {me:?}")
    }
}

macro_rules! engine_into {
    ($($T:ident => $V:ident),*) => {
        $( impl ::core::convert::From<$T> for EngineFrame {
            fn from(x: $T) -> EngineFrame { EngineFrame::$V(x) }
        } )*
    };
}
engine_into!(ActionPhase => ActionPhase, Treasures => Treasures, Buys => Buys, NightPhase => Night, Window => Window, ChooseWay => ChooseWay);

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, VecDeque};

    /// The capacity row of `ExtraTurns`: a model of the queue rule, not the engine's body. A turn
    /// of player `x` may play an Outpost that works (only when the previous turn was not `x`'s)
    /// and 0 to 4 Possessions. At its end the Outpost entry and then the possessed entry join the
    /// queue, each merging into the last entry when player and kind match. Every sequence of up
    /// to 30 turns is searched; the longest queue has 3 entries, below the capacity of 4.
    #[test]
    fn extra_turn_queue_model_never_passes_three_entries() {
        type Queue = Vec<(u8, bool, u8)>; // (player, is Outpost, count)
        fn join(mut q: Queue, e: (u8, bool, u8)) -> Queue {
            match q.last_mut() {
                Some(last) if last.0 == e.0 && last.1 == e.1 => last.2 += e.2,
                _ => q.push(e),
            }
            q
        }
        let mut seen: HashMap<(Queue, u8, u8), ()> = HashMap::new();
        let mut frontier: VecDeque<(Queue, Option<u8>, u8, u8)> = VecDeque::from([(vec![], None, 0, 0)]);
        let mut longest = 0;
        while let Some((q, prev, next_normal, turns)) = frontier.pop_front() {
            if turns == 30 {
                continue;
            }
            let (x, rest, next_normal) = match q.split_first() {
                Some((&(p, k, c), rest)) if c > 1 => (p, [&[(p, k, c - 1)], rest].concat(), next_normal),
                Some((&(p, _, _), rest)) => (p, rest.to_vec(), next_normal),
                None => (next_normal, vec![], 1 - next_normal),
            };
            for outpost in [false, true] {
                if outpost && prev == Some(x) {
                    continue;
                }
                for possessions in 0..=4u8 {
                    let mut q2 = rest.clone();
                    if outpost {
                        q2 = join(q2, (x, true, 1));
                    }
                    if possessions > 0 {
                        q2 = join(q2, (1 - x, false, possessions));
                    }
                    longest = longest.max(q2.len());
                    if seen.insert((q2.clone(), x, next_normal), ()).is_none() {
                        frontier.push_back((q2, Some(x), next_normal, turns + 1));
                    }
                }
            }
        }
        assert_eq!(longest, 3);
    }
}
