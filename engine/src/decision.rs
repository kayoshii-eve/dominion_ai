//! Decisions: what the caller sees, and how a pause and its answer are paired.
//!
//! Granularity (ADR 0010): one card, one mode, or Stop per decision. A choice of several cards
//! is a run of such decisions that the engine owns (G3): the card asks once for a set, with a
//! filter and bounds, and receives the whole `Selection` once. Within the run each pick may not
//! name a kind below the previous pick, so every multiset of cards has exactly one path.

use crate::card::{Hook, Selection, Spent};
use crate::frame::Frame;
use crate::ids::{CardId, Player, Slot, CARD_COUNT};
use crate::state::State;
use crate::turn::Phase;
use crate::zones::Loc;

/// The action vocabulary. Fixed for the life of the project: every named thing in
/// `data/cards`, then `MAX_MODES` mode indices, then Stop.
///
/// Within one decision each `Choice` has one meaning; the decision kind says which
/// (play this card, buy this card, discard this card, receive this Boon, ...).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Choice {
    Card(CardId),
    Mode(u8),
    #[default]
    Stop,
}

pub const MAX_MODES: usize = 8;

impl Choice {
    /// Size of the policy's output: 783 + 8 + 1 = 792 today.
    pub const SPACE: usize = CARD_COUNT + MAX_MODES + 1;

    pub fn index(self) -> u16 {
        match self {
            Choice::Card(c) => c.0,
            Choice::Mode(m) => CARD_COUNT as u16 + m as u16,
            Choice::Stop => (CARD_COUNT + MAX_MODES) as u16,
        }
    }

    pub fn from_index(i: u16) -> Option<Choice> {
        todo!()
    }
}

/// Where the game stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Decide(Decision),
    Over(GameResult),
}

impl Status {
    pub fn over(self) -> Option<GameResult> {
        match self {
            Status::Over(r) => Some(r),
            Status::Decide(_) => None,
        }
    }
}

/// One pending decision. Never has fewer than two legal choices: the engine answers forced
/// decisions itself and does not log them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decision {
    /// Who chooses. Differs from `subject` when a turn is controlled by another player.
    pub actor: Player,
    /// Whose decision it is under the rules.
    pub subject: Player,
    pub kind: DecisionKind,
}

/// Which pause asked. Stable: built from the asker's `CardId` and the pause's position in the
/// asker's frame list, both derived, never hand-numbered.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DecisionKind {
    pub asker: Asker,
    pub step: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Asker {
    /// A card, landscape, or component's own code (Throne Room's target, Militia's discard).
    Card(CardId),
    /// The turn structure (play an Action, buy, order simultaneous effects, choose a Way).
    Turn(Phase),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GameResult {
    pub vp: [i16; Player::COUNT],
    /// `None` for a tie.
    pub winner: Option<Player>,
    pub turns: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Illegal {
    GameOver,
    NotOffered(Choice),
}

/// Legal choices of one decision, inline. A decision offers at most the kinds in one zone
/// (`MAX_KINDS`, 64), the landscapes (6), the modes (8), and Stop: 79, under `MAX`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Legal {
    len: u16,
    items: [Choice; Legal::MAX],
}

impl Legal {
    pub const MAX: usize = 128;

    pub fn as_slice(&self) -> &[Choice] {
        &self.items[..self.len as usize]
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub(crate) fn push(&mut self, c: Choice) {
        todo!()
    }

    /// Writes a 0/1 mask over `Choice::SPACE`, for the batched binding.
    pub fn write_mask(&self, out: &mut [u8]) {
        todo!()
    }
}

// --- The pairing of a pause with its answer -------------------------------------------------

/// A pause that waits for a decision. The answer type is fixed by the pause: a Throne Room
/// target resumes with `Option<Slot>`, a Militia discard with `Slot`, a Sentry fate with the
/// card's own `Fate` enum. The engine decodes the caller's `Choice` into `Self::Answer` through
/// `Answer::parse` and `allows`, the same two functions that produced the legal list, so a
/// pause can never be resumed with a choice it does not handle, and the match inside
/// `resume` is exhaustive over exactly the choices it offered.
pub(crate) trait Decide: Copy + Into<Frame> {
    type Answer: Answer;

    /// Whose decision under the rules. The actor is derived from this and turn control.
    fn subject(&self) -> Player;

    /// The candidates before filtering: a zone, the triggers waiting in a window, the modes.
    fn among(&self, s: &State) -> <Self::Answer as Answer>::Among;

    /// The filter. Shared by legal-choice listing and by validation of the caller's choice.
    fn allows(&self, s: &State, a: Self::Answer) -> bool {
        true
    }

    fn resume(self, h: Hook<'_>, a: Self::Answer);
}

/// A pause that waits for the steps planned before it to finish, then continues (Throne
/// Room's second play, a Duration's next-turn half). It reads the state as those steps left it.
pub(crate) trait Then: Copy + Into<Frame> {
    fn resume(self, h: Hook<'_>);
}

/// A pause that asks for a set of cards (G3). The engine runs the picks, one card kind or Stop
/// per decision in non-decreasing kind order, marks the picked cards, and calls `take` once
/// with the whole selection.
pub(crate) trait Selects: Copy + Into<Frame> {
    fn subject(&self) -> Player;
    fn set(&self, s: &State) -> SetSpec;
    fn allows(&self, s: &State, card: Slot) -> bool {
        true
    }
    /// Must consume `sel` exactly once: only `Plan`'s `*_selected` methods take a `Selection`
    /// and only they return `Spent`.
    fn take(self, h: Hook<'_>, sel: Selection) -> Spent;
}

/// Where a set pick takes cards from, and how many.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SetSpec {
    pub(crate) from: Loc,
    pub(crate) min: u8,
    pub(crate) max: u8,
}

/// A type a decision can resolve to.
pub(crate) trait Answer: Copy {
    type Among: Copy;
    fn each(among: Self::Among, s: &State, f: &mut dyn FnMut(Self));
    fn choice(self, s: &State) -> Choice;
    fn parse(among: Self::Among, s: &State, c: Choice) -> Option<Self>;
}

/// Candidate cards: the kinds present in `place`, ascending by slot, starting at `floor`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Among {
    pub(crate) place: Place,
    /// For unordered multi-card picks: the previous pick. Equal kinds may repeat; lower kinds
    /// may not, so the run of picks is non-decreasing and each multiset has one path.
    pub(crate) floor: Slot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Zone(Loc),
    /// Supply piles whose top card can be taken (buy, gain, Band of Misfits).
    SupplyTops,
    /// Events and other landscapes that can be bought.
    Buyable,
    /// Ways in the game (Way of the Mouse).
    Ways,
    /// Druid's three set-aside Boons.
    DruidBoons,
    /// Sources of the effects waiting in the current trigger window.
    Window,
}

impl Among {
    pub(crate) fn hand(p: Player) -> Among {
        Among { place: Place::Zone(Loc::Hand(p)), floor: Slot::FIRST }
    }

    pub(crate) fn aside(p: Player) -> Among {
        Among { place: Place::Zone(Loc::Aside(p)), floor: Slot::FIRST }
    }

    pub(crate) fn supply() -> Among {
        Among { place: Place::SupplyTops, floor: Slot::FIRST }
    }

    pub(crate) fn from(self, floor: Slot) -> Among {
        Among { floor, ..self }
    }
}

/// A required pick: Stop is never offered.
impl Answer for Slot {
    type Among = Among;

    fn each(among: Among, s: &State, f: &mut dyn FnMut(Slot)) {
        todo!("kinds present in the place, >= floor")
    }

    fn choice(self, s: &State) -> Choice {
        Choice::Card(s.id(self))
    }

    fn parse(among: Among, s: &State, c: Choice) -> Option<Slot> {
        todo!("Card(id) -> slot, present in the place, >= floor; anything else -> None")
    }
}

/// An optional pick ("you may"): Stop is offered and resumes with `None`.
impl Answer for Option<Slot> {
    type Among = Among;

    fn each(among: Among, s: &State, f: &mut dyn FnMut(Option<Slot>)) {
        todo!("f(None), then every Slot candidate")
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            Some(x) => Choice::Card(s.id(x)),
            None => Choice::Stop,
        }
    }

    fn parse(among: Among, s: &State, c: Choice) -> Option<Option<Slot>> {
        match c {
            Choice::Stop => Some(None),
            other => <Slot as Answer>::parse(among, s, other).map(Some),
        }
    }
}

/// Declares a card's own answer enum ("trash, discard, or put back"). Each variant is one
/// `Choice::Mode`. At most `MAX_MODES` variants.
macro_rules! modes {
    ($vis:vis enum $M:ident { $($V:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis enum $M { $($V),+ }

        impl $crate::decision::Answer for $M {
            type Among = ();

            fn each(_: (), _: &$crate::state::State, f: &mut dyn FnMut(Self)) {
                $( f($M::$V); )+
            }

            fn choice(self, _: &$crate::state::State) -> $crate::decision::Choice {
                $crate::decision::Choice::Mode(self as u8)
            }

            fn parse(_: (), _: &$crate::state::State, c: $crate::decision::Choice) -> Option<Self> {
                const ALL: &[$M] = &[$($M::$V),+];
                const _: () = assert!(ALL.len() <= $crate::decision::MAX_MODES);
                match c {
                    $crate::decision::Choice::Mode(i) => ALL.get(i as usize).copied(),
                    _ => None,
                }
            }
        }
    };
}
pub(crate) use modes;

/// Lists the legal choices of a `Decide` pause. Generic over the pause, so the listing and the
/// validation in `answer` go through the same `among`, `each`, `parse`, and `allows`.
pub(crate) fn legal_of<D: Decide>(d: &D, s: &State, out: &mut Legal) {
    let among = d.among(s);
    D::Answer::each(among, s, &mut |a| {
        if d.allows(s, a) {
            out.push(a.choice(s));
        }
    });
}

/// Decodes `c` for pause `d` and resumes it. `Err` if `d` did not offer `c`.
pub(crate) fn answer<D: Decide>(d: D, h: Hook<'_>, c: Choice) -> Result<(), Illegal> {
    let s = h.state();
    let among = d.among(s);
    let a = D::Answer::parse(among, s, c).filter(|a| d.allows(s, *a)).ok_or(Illegal::NotOffered(c))?;
    d.resume(h, a);
    Ok(())
}
