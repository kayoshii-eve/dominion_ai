//! Decisions: what the caller sees, and how a pause and its answer are paired.
//!
//! Granularity (ADR 0010): one card, one mode, or Stop per decision. A choice of several cards
//! is a run of such decisions that the engine owns (G3): the card asks once for a set, with a
//! filter and bounds, and receives the whole `Selection` once. Within the run each pick may not
//! name a kind below the previous pick, so every multiset of cards has exactly one path.
//!
//! "No" has one encoding: Stop (B8). An optional pick answers `Option<Slot>`, an optional mode
//! answers `Option<M>`. A `modes!` enum should not have a variant that means "decline";
//! `build.rs` refuses a few usual names, which is a name lint and cannot read meaning.
//!
//! Every pause trait takes the card `C` it belongs to (`impl Decide<ThroneRoom> for Choose`),
//! so its hook is `Hook<'_, C>` (card.rs, "The brand"). The turn structure's pauses are
//! implemented for `turn::Engine`, which card code cannot name.

use crate::card::{Hook, Selection, Spent};
use crate::cards::CardFrame;
use crate::ids::{Boon, CardId, Player, Slot, CARD_COUNT};
use crate::state::State;
use crate::turn::{Outcome, Phase, Source, Window};
use crate::zones::Loc;

/// The action vocabulary. Fixed for the life of the project: the `MAX_MODES` mode indices, then
/// Stop, then every named thing in `data/cards` by its card number. Modes and Stop come first,
/// so appending a card to `data/cards/ids.txt` moves no existing index (A1).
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
    /// Index of Stop. Mode `m` is `m`.
    pub const STOP: u16 = MAX_MODES as u16;
    /// Index of card number 0. Card number `c` is `FIRST_CARD + c`.
    pub const FIRST_CARD: u16 = MAX_MODES as u16 + 1;
    /// Size of the policy's output: 8 + 1 + 783 = 792 today. Grows only at the end.
    pub const SPACE: usize = MAX_MODES + 1 + CARD_COUNT;
    /// Pay off one Debt (Q-0021): the last mode, kept out of every decision's own answers (the
    /// assert in `modes!`, `TreasureAnswer`), so it means the same at every decision.
    pub const PAY_DEBT: Choice = Choice::Mode(MAX_MODES as u8 - 1);
    /// Return one Coffers for a coin, offered beside `PAY_DEBT` and like it (`offers_coffers`).
    pub const SPEND_COFFERS: Choice = Choice::Mode(MAX_MODES as u8 - 2);
    /// Return one Villagers for an Action, offered at the Action phase's decision.
    pub const SPEND_VILLAGER: Choice = Choice::Mode(MAX_MODES as u8 - 3);

    /// Whether this choice, answering a decision of `kind`, moves a token and leaves the decision
    /// to be asked again. `SPEND_VILLAGER` is that only at the Action phase's decision: a card
    /// with six modes means something else by it.
    pub fn is_token_move(self, kind: DecisionKind) -> bool {
        self == Choice::PAY_DEBT
            || self == Choice::SPEND_COFFERS
            || (self == Choice::SPEND_VILLAGER && kind == DecisionKind { asker: Asker::Turn(Phase::Action), step: 0 })
    }

    pub fn index(self) -> u16 {
        match self {
            Choice::Mode(m) => m as u16,
            Choice::Stop => Self::STOP,
            Choice::Card(c) => Self::FIRST_CARD + c.0,
        }
    }

    pub fn from_index(i: u16) -> Option<Choice> {
        match i {
            _ if i < Self::STOP => Some(Choice::Mode(i as u8)),
            Self::STOP => Some(Choice::Stop),
            _ if ((i - Self::FIRST_CARD) as usize) < CARD_COUNT => Some(Choice::Card(CardId(i - Self::FIRST_CARD))),
            _ => None,
        }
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
/// asker's frame list, both derived, never hand-numbered. The place to act between two of a card's
/// instructions (`turn::MayAct`) comes after the list.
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
/// (`MAX_KINDS`, 63), the landscapes (6), the modes (8), and Stop: 78, under `MAX`. A decision
/// that names any card (later expansions) needs a different shape (design document, later work).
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

    pub(crate) const EMPTY: Legal = Legal { len: 0, items: [Choice::Stop; Legal::MAX] };

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn contains(&self, c: Choice) -> bool {
        self.as_slice().contains(&c)
    }

    /// A decision offers at most `MAX` choices (above), so a full list is a wrong bound.
    pub(crate) fn push(&mut self, c: Choice) {
        assert!(self.len() < Legal::MAX, "a decision offered more than Legal::MAX choices");
        self.items[self.len()] = c;
        self.len += 1;
    }

    /// Writes a 0/1 mask over `Choice::SPACE`, for the batched binding. `out` holds at least
    /// `Choice::SPACE` entries; the rest are left alone.
    pub fn write_mask(&self, out: &mut [u8]) {
        out[..Choice::SPACE].fill(0);
        for c in self.as_slice() {
            out[c.index() as usize] = 1;
        }
    }
}

// --- The pairing of a pause with its answer -------------------------------------------------

/// A pause of card `C` that waits for a decision. The answer type is fixed by the pause: a Throne Room
/// target resumes with `Option<Slot>`, a Militia discard with `Slot`, a Sentry fate with the
/// card's own `Fate` enum. The engine decodes the caller's `Choice` into `Self::Answer` through
/// `Answer::parse` and `allows`, the same two functions that produced the legal list, so a
/// pause can never be resumed with a choice it does not handle, and the match inside
/// `resume` is exhaustive over exactly the choices it offered.
///
/// `Plan::<C>::ask` takes only pauses implemented for `C` and listed in a card's `frames!`
/// (`Into<CardFrame>`); the turn structure's own pauses are `Decide<Engine>`, so card code
/// cannot ask them (B6).
pub(crate) trait Decide<C>: Copy {
    type Answer: Answer;

    /// Whose decision under the rules. The actor is derived from this and turn control.
    fn subject(&self) -> Player;

    /// The candidates before filtering: a zone, the triggers waiting in a window, the modes.
    fn among(&self, s: &State) -> <Self::Answer as Answer>::Among;

    /// The filter. Shared by legal-choice listing and by validation of the caller's choice.
    fn allows(&self, _s: &State, _a: Self::Answer) -> bool {
        true
    }

    fn resume(self, h: Hook<'_, C>, a: Self::Answer);
}

/// A pause that waits for the steps planned before it to finish, then continues (Library's
/// next card). It reads the state as those steps left it.
pub(crate) trait Then<C>: Copy {
    fn resume(self, h: Hook<'_, C>);
}

/// A continuation that receives what the step just before it did: "if you did", "the card
/// you drew" (B10). Planned only through `Did::after`, which a step returns, so it always
/// follows a step. The outcome reaches it directly from the step, so another step run in
/// between by a window cannot overwrite it.
pub(crate) trait After<C>: Copy {
    fn resume(self, h: Hook<'_, C>, did: Outcome);
}

/// An effect that runs later, when `when` happens: a Duration's next turn, a delayed trigger
/// for the rest of this turn (Merchant, The River's Gift). The engine keeps it in
/// `State::pending` and merges identical copies with a count (F4, B4). It carries nothing of its
/// own (`frames!` checks that it is zero-sized) and reads its player from `Fired::player`, so the
/// number of distinct entries is bounded by the `later` variants of the kinds, Boons,
/// landscapes and States in the game.
pub(crate) trait Later<C>: Copy {
    /// Whether this event concerns the effect. The window lists the effect only when it does.
    fn wants(&self, _s: &State, _f: &crate::card::Fired) -> bool {
        true
    }

    fn resume(self, h: Hook<'_, C>, f: crate::card::Fired);
}

/// A pause that asks for a set of cards (G3). The engine runs the picks, one card kind or Stop
/// per decision in non-decreasing kind order, marks the picked cards, and calls `take` once
/// with the whole selection.
pub(crate) trait Selects<C>: Copy + Into<CardFrame> {
    fn subject(&self) -> Player;
    fn set(&self, s: &State) -> SetSpec;
    fn allows(&self, _s: &State, _card: Slot) -> bool {
        true
    }
    /// Must consume `sel` exactly once: only `Plan`'s `*_selected` methods take a `Selection`
    /// and only they return `Spent`.
    fn take(self, h: Hook<'_, C>, sel: Selection) -> Spent;
}

/// Where a set pick takes cards from, and how many. Evaluated when the pick is reached, so
/// bounds read after the steps planned before it (Poacher's empty piles).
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
///
/// The fields are hidden from `cards/`: card code builds one with `hand`, `zone` or `supply`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Among {
    pub(in crate::kernel) place: Place,
    /// For unordered multi-card picks: the previous pick. Equal kinds may repeat; lower kinds
    /// may not, so the run of picks is non-decreasing and each multiset has one path.
    pub(in crate::kernel) floor: Slot,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Zone(Loc),
    /// Supply piles whose top card can be taken (buy, gain, Band of Misfits, Overlord).
    SupplyTops,
    /// Every card of the game, wherever its copies are: a card to name.
    Kinds,
}

impl Among {
    pub(crate) fn hand(p: Player) -> Among {
        Among::zone(Loc::Hand(p))
    }

    pub(crate) fn zone(at: Loc) -> Among {
        Among { place: Place::Zone(at), floor: Slot::FIRST }
    }

    pub(crate) fn supply() -> Among {
        Among { place: Place::SupplyTops, floor: Slot::FIRST }
    }

    pub(crate) fn kinds() -> Among {
        Among { place: Place::Kinds, floor: Slot::FIRST }
    }

    #[expect(dead_code, reason = "no caller; a candidate for deletion if no pick needs to set its floor")]
    pub(in crate::kernel) fn from(self, floor: Slot) -> Among {
        Among { floor, ..self }
    }
}

/// A required pick: Stop is never offered.
impl Answer for Slot {
    type Among = Among;

    fn each(among: Among, s: &State, f: &mut dyn FnMut(Slot)) {
        match among.place {
            Place::Zone(at) => s.zones.kinds_in(at, among.floor, f),
            Place::Kinds => s.kinds.slots().filter(|&k| k >= among.floor).for_each(f),
            // The piles beside the Supply are in the same zone, and nothing gains from them by
            // "a card from the Supply" (Dominion-Nocturne-Rules p.3).
            Place::SupplyTops => s.zones.kinds_in(Loc::Supply, among.floor, &mut |k| {
                if s.in_supply(k) {
                    f(k);
                }
            }),
        }
    }

    fn choice(self, s: &State) -> Choice {
        Choice::Card(s.id(self))
    }

    fn parse(among: Among, s: &State, c: Choice) -> Option<Slot> {
        let Choice::Card(id) = c else { return None };
        let slot = s.slot_of(id)?;
        let mut offered = false;
        Self::each(among, s, &mut |k| offered |= k == slot);
        offered.then_some(slot)
    }
}

/// An optional pick ("you may"): Stop is offered and resumes with `None`.
impl Answer for Option<Slot> {
    type Among = Among;

    fn each(among: Among, s: &State, f: &mut dyn FnMut(Option<Slot>)) {
        f(None);
        <Slot as Answer>::each(among, s, &mut |k| f(Some(k)));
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

/// Druid's set-aside Boons: the Boon's card number is the choice.
impl Answer for Boon {
    type Among = ();

    fn each(_: (), s: &State, f: &mut dyn FnMut(Boon)) {
        for b in s.fate.druid.into_iter().flatten() {
            f(b);
        }
    }

    fn choice(self, _s: &State) -> Choice {
        Choice::Card(self.id())
    }

    fn parse(_: (), s: &State, c: Choice) -> Option<Boon> {
        let Choice::Card(id) = c else { return None };
        s.fate.druid.into_iter().flatten().find(|b| b.id() == id)
    }
}

/// A Boon a card turned over and holds (`FateDecks::turned`): its card number is the choice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Turned(pub(crate) Boon);

impl Answer for Turned {
    type Among = ();

    fn each(_: (), s: &State, f: &mut dyn FnMut(Turned)) {
        (0..12).filter(|i| s.fate.turned >> i & 1 != 0).for_each(|i| f(Turned(Boon(i))));
    }

    fn choice(self, _s: &State) -> Choice {
        Choice::Card(self.0.id())
    }

    fn parse(_: (), s: &State, c: Choice) -> Option<Turned> {
        let mut found = None;
        Self::each((), s, &mut |t| {
            if Choice::Card(t.0.id()) == c {
                found = Some(t);
            }
        });
        found
    }
}

impl Answer for Option<Turned> {
    type Among = ();

    fn each(_: (), s: &State, f: &mut dyn FnMut(Option<Turned>)) {
        f(None);
        Turned::each((), s, &mut |t| f(Some(t)));
    }

    fn choice(self, s: &State) -> Choice {
        self.map_or(Choice::Stop, |t| t.choice(s))
    }

    fn parse(_: (), s: &State, c: Choice) -> Option<Option<Turned>> {
        match c {
            Choice::Stop => Some(None),
            other => Turned::parse((), s, other).map(Some),
        }
    }
}

/// A trigger window's pick: the source of the next effect, or Stop when every waiting effect
/// is optional. A source is named by its card number, whether it is a card in a zone, a
/// landscape, a State, or a pending effect (B2). Sources that share a card number are one
/// choice, the first listed. A window with no source offers nothing, not even Stop, so it
/// closes without a decision.
impl Answer for Option<Source> {
    type Among = Window;

    fn each(w: Window, s: &State, f: &mut dyn FnMut(Option<Source>)) {
        let mut all_optional = true;
        let mut any = false;
        w.sources(s, &mut |_, optional| {
            any = true;
            all_optional &= optional;
        });
        if !any {
            return;
        }
        if all_optional {
            f(None);
        }
        let mut named = Legal::EMPTY;
        w.sources(s, &mut |src, _| {
            let c = Choice::Card(s.source_id(src));
            if !named.contains(c) {
                named.push(c);
                f(Some(src));
            }
        });
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            Some(src) => Choice::Card(s.source_id(src)),
            None => Choice::Stop,
        }
    }

    fn parse(w: Window, s: &State, c: Choice) -> Option<Option<Source>> {
        let mut found = None;
        Self::each(w, s, &mut |a| {
            if found.is_none() && a.choice(s) == c {
                found = Some(a);
            }
        });
        found
    }
}

/// A `modes!` enum. Implemented only by the macro.
pub(crate) trait Modes: Copy + 'static {
    const ALL: &'static [Self];
    fn index(self) -> u8;
}

impl<M: Modes> Answer for M {
    type Among = ();

    fn each(_: (), _: &State, f: &mut dyn FnMut(M)) {
        for &m in M::ALL {
            f(m);
        }
    }

    fn choice(self, _: &State) -> Choice {
        Choice::Mode(self.index())
    }

    fn parse(_: (), _: &State, c: Choice) -> Option<M> {
        match c {
            Choice::Mode(i) => M::ALL.get(i as usize).copied(),
            _ => None,
        }
    }
}

/// An optional mode: Stop resumes with `None` (B8).
impl<M: Modes> Answer for Option<M> {
    type Among = ();

    fn each(_: (), s: &State, f: &mut dyn FnMut(Option<M>)) {
        f(None);
        <M as Answer>::each((), s, &mut |m| f(Some(m)));
    }

    fn choice(self, s: &State) -> Choice {
        self.map_or(Choice::Stop, |m| m.choice(s))
    }

    fn parse(_: (), s: &State, c: Choice) -> Option<Option<M>> {
        match c {
            Choice::Stop => Some(None),
            other => <M as Answer>::parse((), s, other).map(Some),
        }
    }
}

/// Declares a card's own answer enum ("trash, discard, or put back"). Each variant is one
/// `Choice::Mode`. At most `MAX_MODES - 2` variants: the last two modes are
/// `Choice::SPEND_COFFERS` and `Choice::PAY_DEBT`, offered beside any decision's answers. For
/// "or decline", answer `Option<ThisEnum>`.
macro_rules! modes {
    ($vis:vis enum $M:ident { $($V:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis enum $M { $($V),+ }

        impl $crate::decision::Modes for $M {
            const ALL: &'static [$M] = &[$($M::$V),+];
            fn index(self) -> u8 {
                self as u8
            }
        }

        // A free constant, evaluated whether or not the enum is used.
        const _: () = assert!(<$M as $crate::decision::Modes>::ALL.len() <= $crate::decision::MAX_MODES - 2);
    };
}
pub(crate) use modes;

/// Lists the legal choices of a `Decide` pause. Generic over the pause, so the listing and the
/// validation in `answer` go through the same `among`, `each`, `parse`, and `allows`.
pub(crate) fn legal_of<C, D: Decide<C>>(d: &D, s: &State, out: &mut Legal) {
    let among = d.among(s);
    D::Answer::each(among, s, &mut |a| {
        if d.allows(s, a) {
            out.push(a.choice(s));
        }
    });
}

/// Decodes `c` for pause `d` and resumes it. `Err` if `d` did not offer `c`.
pub(crate) fn answer<C, D: Decide<C>>(d: D, h: Hook<'_, C>, c: Choice) -> Result<(), Illegal> {
    let s = h.state();
    let among = d.among(s);
    let a = D::Answer::parse(among, s, c).filter(|a| d.allows(s, *a)).ok_or(Illegal::NotOffered(c))?;
    d.resume(h, a);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A1: modes and Stop sit before the cards, so their indices do not depend on how many
    /// cards `ids.txt` holds, and every index decodes back to the same choice. The last card
    /// of today's `ids.txt` is pinned too, so renumbering the vocabulary fails here.
    #[test]
    fn choice_index_is_stable_and_round_trips() {
        assert_eq!(Choice::Mode(0).index(), 0);
        assert_eq!(Choice::Stop.index(), MAX_MODES as u16);
        assert_eq!(Choice::Card(CardId(0)).index(), MAX_MODES as u16 + 1);
        assert_eq!(Choice::Card(CardId(782)).index(), 791);
        assert_eq!(Choice::from_index(791), Some(Choice::Card(CardId(782))));
        for i in 0..Choice::SPACE as u16 {
            let c = Choice::from_index(i).expect("every index below SPACE decodes");
            assert_eq!(c.index(), i);
        }
        assert_eq!(Choice::from_index(Choice::SPACE as u16), None);
    }
}
