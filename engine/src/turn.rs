//! The turn structure, the engine's steps and decisions, extra turns, and turn control.
//!
//! The engine's frames are the same kind of data as card frames and pair with their answers the
//! same way (`Decide`).

use crate::card::{Hook, Me};
use crate::chance::Chance;
use crate::decision::{Among, Answer, Choice, Decide, Illegal, Legal};
use crate::frame::{Answered, Asking, Frame, Paused, Steps};
use crate::ids::{Player, Slot};
use crate::state::{Inline, State};
use crate::zones::{Loc, PlayRef};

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

/// Timings that collect triggers and deferred effects.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum When {
    #[default]
    StartOfTurn,
    /// Another player played an Attack: the window opens ahead of that Attack's effects (Dominion2nd p.13).
    AttackPlayed,
    /// An Action resolved and is still in play (Royal Carriage, Dominion-Adventures-Rules p.14).
    ActionResolved,
    Gain,
    Trash,
    Shuffle,
    CleanupStart,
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
    /// Outpost does something only the first time it is played in a turn, and only if the
    /// previous turn was another player's (Seaside2nd p.5).
    pub(crate) outpost_played: bool,
    pub(crate) previous_was_mine: bool,
    pub(crate) number: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum TurnKind {
    #[default]
    Normal,
    Outpost,
    /// Possessed by `by`: `by` decides, gains go to `by`'s discard pile, trashed cards of the
    /// possessed player are set aside until after Clean-up (Dominion-Alchemy-Rules p.5).
    Possessed {
        by: Player,
    },
}

/// A queued extra turn. Extra turns do not count for the tie-breaker.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ExtraTurn {
    pub(crate) player: Player,
    pub(crate) kind: TurnKind,
}

/// Extra turns waiting, in the order they run: after this turn is completely over, an Outpost
/// turn before a Possession turn played in the same turn (Dominion-Alchemy-Rules p.5).
pub(crate) type ExtraTurns = Inline<ExtraTurn, 4>;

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
    VpTokens(i8),
}

/// One step of a plan (G1). Each runs to completion, with every window it opens, before the
/// next step of the same plan starts. Closed: card code builds them only through `Plan`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Counter(Counter),
    /// Draws `left` more cards. Pauses at a shuffle, which is a window (`When::Shuffle`).
    Draw {
        player: Player,
        left: u8,
    },
    Look {
        player: Player,
        n: u8,
    },
    Reveal {
        player: Player,
        card: Slot,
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
    MoveTop {
        player: Player,
        i: u8,
        to: Loc,
    },
    DiscardSelected {
        from: Loc,
    },
    TrashSelected {
        from: Loc,
    },
    /// Plays `card` from `from`, `times` plays in a row. `by` is added to its `keeps`.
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
    Become {
        me: Me,
        card: Slot,
    },
    ToTavern(Me),
    ExtraTurn(ExtraTurn),
    /// One Hex for every player in the bit set `victims`.
    HexEach {
        victims: u8,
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
    /// One play of `me`: the reaction window if it is an Attack (once per play), the Way choice,
    /// then its instructions `follow` times (Reckless: twice, still one play, F2), then
    /// `Resolved`.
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
    Step(Step),
}

/// "Play an Action card, or stop."
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ActionPhase {
    pub(crate) player: Player,
}

impl Decide for ActionPhase {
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

    fn resume(self, h: Hook<'_>, a: Option<Slot>) {
        todo!("None: plan Treasures. Some(c): plan -1 Action, play c from hand, ActionPhase again")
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

impl Decide for Treasures {
    type Answer = TreasureAnswer;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.player)
    }

    fn resume(self, h: Hook<'_>, a: TreasureAnswer) {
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
        todo!("Stop, PayDebt when debt and coins, then piles and Events when no debt")
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            BuyAnswer::Card(c) => Choice::Card(s.id(c)),
            BuyAnswer::Event(i) => Choice::Card(s.landscapes.ids.as_slice()[i as usize]),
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

impl Decide for Buys {
    type Answer = BuyAnswer;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) {}

    fn resume(self, h: Hook<'_>, a: BuyAnswer) {
        todo!()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NightPhase {
    pub(crate) player: Player,
}

impl Decide for NightPhase {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.player)
    }

    fn resume(self, h: Hook<'_>, a: Option<Slot>) {
        todo!()
    }
}

/// A trigger window. Candidates are recomputed from the state each time the window is on top,
/// so the window stores no list that could go stale. The player picks which source resolves
/// next, even when some are mandatory (Dominion2nd p.9); same-kind sources are one choice.
/// When effects of both players wait, the player whose turn it is goes first (Dominion2nd p.9).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Window {
    pub(crate) when: When,
    pub(crate) player: Player,
    pub(crate) about: Option<PlayRef>,
    /// Kinds already used in this window, a bit per `Slot`. Assumption (Q-0005): each reaction
    /// kind is offered once per window. A bit set cannot overflow.
    pub(crate) used: [u8; 8],
}

impl Decide for Window {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, s: &State) -> Among {
        todo!("Among {{ place: Place::Window, .. }}")
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        todo!("None only when every live candidate is optional")
    }

    fn resume(self, h: Hook<'_>, a: Option<Slot>) {
        todo!()
    }
}

/// "Use a Way instead of this card's instructions, or not." Stop: the card's own instructions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ChooseWay {
    pub(crate) me: Me,
}

impl Decide for ChooseWay {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner
    }

    fn among(&self, s: &State) -> Among {
        todo!("Among {{ place: Place::Ways, .. }}")
    }

    fn resume(self, h: Hook<'_>, a: Option<Slot>) {
        todo!("Way of the Mouse: run the set-aside card's PLAY with Me {{ this: This::Aside, card: mouse, ..me }}")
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

    /// The turn procedure and the steps.
    ///
    /// StartTurn: the first queued extra turn whose rules allow it, else the next player's turn.
    ///   Possessed: controller = possessor, who sees the possessed player's cards all turn.
    ///   Plan the start-of-turn window, then ActionPhase.
    /// Cleanup: the CleanupStart window; stay = zones.staying(hosts of pending effects); every
    ///   other in-play card, then the hand, to the discard pile (top card: see `Own::discard_top`);
    ///   a Reckless card returns to its pile instead (Plunder p.8); draw `cleanup_draw`.
    /// EndTurn: a possessed player's set-aside trashed cards go to their discard pile; game end
    ///   (Province pile empty, or three Supply piles empty; Dominion2nd p.4); next turn.
    /// Step::Gain: the destination override for a possessed gainer happens here, before the move.
    fn proceed(self, s: &mut State, steps: &mut Steps, chance: &mut dyn Chance) {
        todo!()
    }
}

macro_rules! engine_into {
    ($($T:ident => $V:ident),*) => {
        $( impl ::core::convert::From<$T> for Frame {
            fn from(x: $T) -> Frame { Frame::Engine(EngineFrame::$V(x)) }
        } )*
    };
}
engine_into!(ActionPhase => ActionPhase, Treasures => Treasures, Buys => Buys, NightPhase => Night, Window => Window, ChooseWay => ChooseWay);
