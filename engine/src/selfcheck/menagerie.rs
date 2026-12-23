//! What the Menagerie cards count, apart from the cards: read from the choices and the public log
//! of the plays, never from a card's own frames. The Horses that should be in their pile; the
//! benefits a Scrap owes for the cost of the card trashed; the hand a Hunting Lodge leaves when it
//! is taken up on its new hand; and what a step with Scrap, Groom, Paddock or Hunting Lodge adds to
//! the turn's Actions, Buys and coins and takes from the Silver pile. What a Barge owes is
//! `OwedRecord`'s.

use super::events::{self, EventRecord};
use crate::card::This;
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Cost, Types};
use crate::state::{Heir, State};
use crate::turn::{EngineFrame, Phase, Step, TurnKind, When};
use crate::view::{Entry, Play};
use crate::zones::Loc;

/// Scrap's benefits as bits, in the order of its picks. Bit 0, a card, adds nothing compared here.
const ACTION: u8 = 1 << 1;
const BUY: u8 = 1 << 2;
const COIN: u8 = 1 << 3;
const SILVER: u8 = 1 << 4;
const HORSE: u8 = 1 << 5;
const ALL_SIX: u8 = 6;

/// What one step's effects add, when one of the four cards had one in it.
#[derive(Clone, Copy, Debug, Default)]
struct Gives {
    actions: u8,
    buys: u8,
    coins: u16,
    silvers: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MenagerieRecord {
    /// Horses in the pile; `None` in a game without it.
    pile: Option<u8>,
    /// The latest play of the log whose instructions have not been seen to run: a Way's set-aside
    /// card played next replaces them.
    held: Option<(CardId, bool)>,
    /// A Scrap's picks: the benefits picked so far and the picks to go.
    scrap: Option<(u8, u8)>,
    /// A Scrap of a card of six coins or more gives all six once the trash's window has closed.
    all_six: bool,
    /// What a Groom owes for the types of the card it gained, once the gain's window (Port's) has
    /// closed: the turn's part and whether a Horse is among it.
    groom: Option<(Gives, bool)>,
    /// The cards in hand after the new hand of a Hunting Lodge: five, or all its player has left.
    new_hand: Option<u16>,
    gives: Option<Gives>,
    events: EventRecord,
    wrong: Option<&'static str>,
}

impl MenagerieRecord {
    pub(super) fn of(s: &State) -> MenagerieRecord {
        let pile = s.slot_of(id::HORSE).map(|_| 30);
        MenagerieRecord { pile, ..MenagerieRecord::default() }
    }

    fn take_horses(&mut self, n: u8) {
        self.pile = self.pile.map(|p| p.saturating_sub(n));
    }

    fn benefits(&mut self, set: u8) {
        let g = self.gives.get_or_insert_default();
        g.actions += u8::from(set & ACTION != 0);
        g.buys += u8::from(set & BUY != 0);
        g.coins += u16::from(set & COIN != 0);
        g.silvers += u8::from(set & SILVER != 0);
        if set & HORSE != 0 {
            self.take_horses(1);
        }
    }

    /// The gain a Groom made is over: what it owes for the card's types happens.
    fn groomed(&mut self) {
        let Some((owed, horse)) = self.groom.take() else { return };
        let g = self.gives.get_or_insert_default();
        g.silvers += owed.silvers;
        g.actions += owed.actions;
        self.take_horses(u8::from(horse));
    }

    /// One answer, the agent's or the run loop's own; `named`: the card it names as it was then.
    pub(super) fn see(&mut self, s: &State, turn: TurnKind, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        self.events.see(s, d, c, named);
        match (d.kind.asker, d.kind.step, c) {
            // A plain Way runs in place of the play's instructions and logs no play of its own.
            (Asker::Turn(_), 2, Choice::Card(way)) if way != id::WAY_OF_THE_MOUSE => self.held = None,
            (Asker::Card(id::SCRAP), 0, Choice::Card(_)) => {
                if self.scrap.is_some() {
                    self.wrong = Some("a Scrap trashed again with picks of the last still to go");
                }
                self.gives.get_or_insert_default();
                match named.map_or(0, |(_, cost)| cost.coins) {
                    0 => {}
                    n if n >= ALL_SIX => self.all_six = true,
                    n => self.scrap = Some((0, n)),
                }
            }
            (Asker::Card(id::SCRAP), 2, Choice::Mode(m)) => {
                let Some((set, left)) = self.scrap.filter(|&(set, _)| set >> m == 0) else {
                    self.wrong = Some("a Scrap asked for a pick the cost does not give, or one twice");
                    return;
                };
                let set = set | 1 << m;
                self.scrap = (left > 1).then_some((set, left - 1));
                self.gives.get_or_insert_default();
                if left == 1 {
                    self.benefits(set);
                }
            }
            (Asker::Card(id::HUNTING_LODGE), 0, choice) => {
                let size = |loc| s.size(loc);
                let p = d.subject;
                let left = size(Loc::Hand(p)) + size(Loc::Deck(p)) + size(Loc::Discard(p));
                self.new_hand = matches!(choice, Choice::Mode(_)).then_some(left.min(5));
            }
            // A possessed player gains nothing, so nothing follows the gain.
            (Asker::Card(id::GROOM), 0, Choice::Card(card)) => {
                self.groomed();
                let possessed = turn == TurnKind::Possessed;
                let t = info(card).types;
                let heir = card == id::ESTATE && s.inherited(d.subject) != Heir::NotBought;
                self.gives.get_or_insert_default().silvers += u8::from(card == id::SILVER);
                if !possessed {
                    let silvers = u8::from(t.has(Types::TREASURE));
                    let actions = u8::from(t.has(Types::VICTORY));
                    self.groom = Some((Gives { silvers, actions, ..Gives::default() }, t.has(Types::ACTION) || heir));
                }
            }
            _ => {}
        }
    }

    /// A play whose instructions ran; `goes_back`: a Horse's play of a copy that is in play.
    fn ran(&mut self, s: &State, before: &State, card: CardId, goes_back: bool) {
        let passes = 1 + u8::from(super::reckless_pile(s) == Some(card));
        match card {
            id::HORSE if goes_back => {
                self.pile = self.pile.map(|p| p + 1);
            }
            id::SUPPLIES => self.take_horses(passes),
            id::HUNTING_LODGE => self.gives.get_or_insert_default().actions += 2,
            id::PADDOCK => {
                let empty = super::empty_piles(before) as u8;
                for _ in 0..passes {
                    self.take_horses(2);
                    let g = self.gives.get_or_insert_default();
                    g.actions += empty;
                    g.coins += 2;
                }
            }
            _ => {}
        }
    }

    /// The first difference after a step: `d` answered with `c` in `before` led to `s`.
    pub(super) fn stepped(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
        way_waits: bool,
    ) -> Option<String> {
        // A card put into play is there to go back. One played again may have gone back the first
        // time; only a Way can have kept it, and then each play asks for the Way and the question
        // names the copy.
        let waiting_copy_in_play = matches!(s.stack.as_slice().last(),
            Some(Frame::Engine(EngineFrame::ChooseWay(w)))
                if matches!(w.me.this, This::InPlay(r) if s.zones.find(r).is_some()));
        let last = log.iter().rposition(|e| matches!(e, Entry::Played { .. }));
        for (i, e) in log.iter().enumerate() {
            let Entry::Played { card, how, .. } = *e else { continue };
            let goes_back = how == Play::Entered || (Some(i) == last && waiting_copy_in_play);
            if how != Play::Aside {
                if let Some((held, goes_back)) = self.held.take() {
                    self.ran(s, before, held, goes_back);
                }
            }
            self.held = Some((card, goes_back));
        }
        if !way_waits {
            if let Some((held, goes_back)) = self.held.take() {
                self.ran(s, before, held, goes_back);
            }
        }
        let open = |when: When| {
            s.stack.as_slice().iter().any(|f| matches!(f, Frame::Engine(EngineFrame::Window(w)) if w.when == when))
        };
        if !open(When::Trash) && std::mem::take(&mut self.all_six) {
            self.benefits((1 << ALL_SIX) - 1);
        }
        if !open(When::Gain) {
            self.groomed();
        }
        let next = s.decision().map(|d| (d.kind.asker, d.kind.step));
        // Read as soon as the Lodge asks nothing more: what runs after it moves the hand again.
        if !matches!(next, Some((Asker::Card(id::HUNTING_LODGE), _))) {
            if let Some(due) = self.new_hand.take() {
                let has = s.size(Loc::Hand(before.turn.player));
                if s.turn.number == before.turn.number
                    && !more_from_outside(before)
                    && !mate_waits(before)
                    && has != due
                {
                    self.wrong = Some("the hand after a Hunting Lodge's new hand");
                }
            }
        }
        if let Some(wrong) = self.wrong {
            return Some(wrong.to_string());
        }
        let step = events::Step { before, s, d, c, log };
        let (horses, wrong) = self.events.stepped(step, self.pile);
        self.take_horses(horses);
        if wrong.is_some() {
            return wrong;
        }
        // A trash window can ask between the trash and the first pick, so picks may still be to
        // go at a window's decision, never at a phase's own or after the turn.
        let picking = next == Some((Asker::Card(id::SCRAP), 2));
        let gone = s.turn.number != before.turn.number || matches!(next, None | Some((Asker::Turn(_), 0)));
        if (picking && self.scrap.is_none()) || (gone && self.scrap.is_some()) {
            return Some(format!("Scrap picks to go by the record: {:?}, asked: {picking}", self.scrap));
        }
        let held = s.slot_of(id::HORSE).map(|k| s.count(Loc::Supply, k));
        // Supplies and Paddock are counted once for all they gain, and a gain's window can ask
        // before the later Horses leave.
        let to_come = horses_to_come(s, self.events.takes_nothing_yet());
        if !way_waits && held.map(|n| n.saturating_sub(to_come)) != self.pile {
            return Some(format!("{held:?} Horses in the pile, {:?} by the plays and choices", self.pile));
        }
        let gives = self.gives.take()?;
        // A step that ran into the next turn has reset the counters, and the rest of a card
        // around this one can add to them after it (Vassal's second pass).
        if s.turn.number != before.turn.number || more_from_outside(before) {
            return None;
        }
        let spent =
            u8::from(matches!((d.kind.asker, d.kind.step, c), (Asker::Turn(Phase::Action), 0, Choice::Card(_))));
        let silvers = |s: &State| s.slot_of(id::SILVER).map_or(0, |k| s.count(Loc::Supply, k));
        // Paying off Debt takes a coin, and the step can run on to what was being asked.
        let paid = u16::from(c == Choice::PAY_DEBT);
        let has = (s.turn.actions + spent, s.turn.buys, s.turn.coins + paid, silvers(s));
        let due = (
            before.turn.actions + gives.actions,
            before.turn.buys + gives.buys,
            before.turn.coins + gives.coins,
            silvers(before).saturating_sub(gives.silvers),
        );
        let player = s.turn.player;
        (has != due).then(|| format!("{player:?} has {has:?} Actions, Buys, coins and Silvers, {due:?} due"))
    }
}

/// Whether a First Mate is still asking for copies: it draws up to six in the step that leaves it
/// none to offer, which can be the step of a Hunting Lodge's new hand.
pub(super) fn mate_waits(s: &State) -> bool {
    s.stack.as_slice().iter().any(|f| matches!(f, Frame::Card(c) if c.card_id() == id::FIRST_MATE))
}

/// Whether a play around the four cards' can still follow its instructions: its second pass on
/// the Reckless pile, or another play of it. Read from the engine's frames, to leave a step out,
/// never to say what is due.
fn more_from_outside(s: &State) -> bool {
    let ours = |k| matches!(s.id(k), id::SCRAP | id::GROOM | id::PADDOCK | id::HUNTING_LODGE);
    s.stack.as_slice().iter().any(|f| match *f {
        Frame::Engine(EngineFrame::Playing { me, .. }) => !ours(me.card()),
        Frame::Engine(EngineFrame::Resolved { me, plays_left, .. } | EngineFrame::NextPlay { me, plays_left, .. }) => {
            plays_left > 0 && !ours(me.card())
        }
        _ => false,
    })
}

/// The Horses that plays of Supplies and Paddock under way have yet to gain: one for each time
/// Supplies is still to follow its instructions, two for Paddock, and the Horse gain a Paddock has
/// planned (`planned`: no Event's purchase owns the gains that wait).
fn horses_to_come(s: &State, planned: bool) -> u8 {
    let stack = s.stack.as_slice();
    let horse = s.slot_of(id::HORSE);
    let mut to_come = 0;
    let mut paddock = false;
    for f in stack {
        if let Frame::Engine(EngineFrame::Playing { me, follow, .. }) = f {
            match s.id(me.card()) {
                id::SUPPLIES => to_come += follow,
                id::PADDOCK => (to_come, paddock) = (to_come + 2 * follow, true),
                _ => {}
            }
        }
    }
    if paddock && planned {
        let gain =
            |f: &&Frame| matches!(f, Frame::Engine(EngineFrame::Step(Step::Gain { card, .. })) if Some(*card) == horse);
        to_come += stack.iter().filter(gain).count() as u8;
    }
    to_come
}
