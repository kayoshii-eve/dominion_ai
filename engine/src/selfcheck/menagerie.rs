//! What the Menagerie cards count, apart from the cards: read from the choices and the public log
//! of the plays, never from a card's own frames. The Horses that should be in their pile; the
//! benefits a Scrap owes for the cost of the card trashed; the hand a Hunting Lodge leaves when it
//! is taken up on its new hand; and what a step with Scrap, Groom, Paddock or Hunting Lodge adds to
//! the turn's Actions, Buys and coins and takes from the Silver pile. What a Barge owes is
//! `OwedRecord`'s.

use super::events::{self, EventRecord};
use super::types_in_game;
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, CardId, Cost, Player, Slot, Types};
use crate::state::{Heir, State};
use crate::turn::{Counter, EngineFrame, Phase, Step, TurnKind, When};
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

/// Scrap's benefits as bits, in the order of its picks. Bit 0, a card, adds nothing compared here.
const ACTION: u8 = 1 << 1;
const BUY: u8 = 1 << 2;
const COIN: u8 = 1 << 3;
const SILVER: u8 = 1 << 4;
const HORSE: u8 = 1 << 5;
const ALL_SIX: u8 = 6;

/// What one step's effects add, when one of the four cards had one in it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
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
    /// Enchantress replaced a Horse's play: that copy is still in play for a later play of it.
    replaced_horse: bool,
    /// A Scrap's picks: the benefits picked so far and the picks to go.
    scrap: Option<(u8, u8)>,
    /// The Scrap trashes of cards of six coins or more that still give all six, once the trash's
    /// window has closed. A Reckless Scrap can make two in one step.
    all_six: u8,
    /// The Horses that the Scrap picks of the step took. No other card gains one in a step where a
    /// Scrap's six waits below a trash window: its picks come in the Scrap's own resolution, and no
    /// card is played and no Event bought before the six has run.
    picked_horses: u8,
    /// What a Groom owes for the types of the card it gained, once that gain (Port's window) has
    /// run its course: the turn's part and whether a Horse is among it.
    groom: Option<(Gives, bool)>,
    /// A Hunting Lodge's new hand is still to be judged.
    new_hand: bool,
    gives: Option<Gives>,
    events: EventRecord,
    /// The Actions of the Coins of the Realm called in this step.
    called: u8,
    /// Something counted was still to come when the last step stopped: the next one is compared
    /// too, though it may give nothing new.
    owing: bool,
    wrong: Option<&'static str>,
}

impl MenagerieRecord {
    pub(super) fn of(s: &State) -> MenagerieRecord {
        let pile = s.slot_of(id::HORSE).map(|_| 30);
        MenagerieRecord { pile, ..MenagerieRecord::default() }
    }

    /// A test's arranged game may have taken Horses from the pile before the records began.
    #[cfg(test)]
    pub(super) fn begin_at(&mut self, s: &State) {
        self.pile = s.slot_of(id::HORSE).map(|k| s.count(Loc::Supply, k));
    }

    fn take_horses(&mut self, n: u8) {
        self.pile = self.pile.map(|p| p.saturating_sub(n));
    }

    /// A Way sent a card of kind `card` from play back to its pile.
    pub(super) fn sent_back(&mut self, s: &State, card: Slot) {
        if s.id(card) == id::HORSE {
            self.pile = self.pile.map(|p| p + 1);
        }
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
            (Asker::Turn(_), 2, Choice::Card(way)) if way != id::WAY_OF_THE_MOUSE => {
                self.replaced_horse |= way == id::ENCHANTRESS && matches!(self.held, Some((id::HORSE, _)));
                self.held = None;
            }
            // Called between two plays of one card, the second runs in the step of the call.
            (Asker::Turn(_), 1, Choice::Card(id::COIN_OF_THE_REALM)) => self.called += 2,
            (Asker::Card(id::SCRAP), 0, Choice::Card(_)) => {
                if self.scrap.is_some() {
                    self.wrong = Some("a Scrap trashed again with picks of the last still to go");
                }
                self.gives.get_or_insert_default();
                match named.map_or(0, |(_, cost)| cost.coins) {
                    0 => {}
                    n if n >= ALL_SIX => self.all_six += 1,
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
                    let left_in_pile = s.slot_of(id::HORSE).is_some_and(|k| s.count(Loc::Supply, k) > 0);
                    self.picked_horses += u8::from(set & HORSE != 0 && left_in_pile);
                    self.benefits(set);
                }
            }
            (Asker::Card(id::HUNTING_LODGE), 0, choice) => {
                self.new_hand = matches!(choice, Choice::Mode(_));
            }
            // A possessed player gains nothing, so nothing follows the gain.
            (Asker::Card(id::GROOM), 0, Choice::Card(card)) => {
                self.groomed();
                let possessed = turn == TurnKind::Possessed;
                let t = types_in_game(s, card);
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
            id::HUNTING_LODGE => self.gives.get_or_insert_default().actions += 2 * passes,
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
        beside: &super::Beside,
        (gave, priests): (u16, std::ops::RangeInclusive<u16>),
    ) -> Option<String> {
        // A card put into play is there to go back. One played again may have gone back the first
        // time, unless its first play did not run: by a Way, and then each play asks for the Way and
        // the question names the copy, or replaced by Enchantress.
        let waiting_copy_in_play = matches!(s.stack.as_slice().last(),
            Some(Frame::Engine(EngineFrame::ChooseWay(w)))
                if s.still_in_play(w.me));
        let last = log.iter().rposition(|e| matches!(e, Entry::Played { .. }));
        for (i, e) in log.iter().enumerate() {
            let Entry::Played { card, how, .. } = *e else { continue };
            let kept = card == id::HORSE && std::mem::take(&mut self.replaced_horse);
            let goes_back =
                how == Play::Entered || (how == Play::Again && kept) || (Some(i) == last && waiting_copy_in_play);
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
        // With Sewers and Reckless the first trash's six can have run while the second trash's window
        // is open: the log then shows their Horse, apart from that of the step's own picks.
        let horse =
            |e: &&Entry| matches!(e, Entry::Moved { verb: Verb::Gain, cards, .. } if cards.contains(&id::HORSE));
        let picked = std::mem::take(&mut self.picked_horses);
        let logged = (log.iter().filter(horse).count() as u8).saturating_sub(picked);
        let ran = if open(When::Trash) { logged } else { self.all_six };
        for _ in 0..ran.min(self.all_six) {
            self.all_six -= 1;
            self.benefits((1 << ALL_SIX) - 1);
        }
        if !groom_waits(s) {
            self.groomed();
        }
        let next = s.decision().map(|d| (d.kind.asker, d.kind.step));
        // Read as soon as the Lodge asks nothing more: what runs after it moves the hand again.
        if !matches!(next, Some((Asker::Card(id::HUNTING_LODGE), _))) && !open(When::Discard) {
            if std::mem::take(&mut self.new_hand) {
                let p = before.turn.player;
                let has = s.size(Loc::Hand(p));
                // The hand is discarded before its five cards are drawn.
                let of = |v: Verb| {
                    log.iter()
                        .position(|e| matches!(e, Entry::Moved { player, verb, .. } if (*player, *verb) == (p, v)))
                };
                let earlier = of(Verb::DiscardTogether).or(of(Verb::Draw)).unwrap_or(log.len());
                // Five, or all there is: a card gained before the draw (a Tunnel's Gold) is there too.
                let left = has + s.size(Loc::Deck(p)) + s.size(Loc::Discard(p));
                let due = left.min(super::cards_due(before, p, &log[..earlier], 5));
                if super::turn_goes_on(before, s)
                    && !more_from_outside(before)
                    && !mate_waits(before)
                    && i64::from(has) != i64::from(due) + beside.added[before.turn.player.index()].hand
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
        let to_come = horses_to_come(s);
        if !way_waits && held.map(|n| n.saturating_sub(to_come)) != self.pile {
            return Some(format!("{held:?} Horses in the pile, {:?} by the plays and choices", self.pile));
        }
        let called = std::mem::take(&mut self.called);
        let gives = self.gives.take();
        if !std::mem::take(&mut self.owing) && gives.is_none() {
            return None;
        }
        let gives = gives.unwrap_or_default();
        // A step that ran into the next turn has reset the counters, and the rest of a card
        // around this one can add to them after it (Vassal's second pass).
        if s.turn.number != before.turn.number || more_from_outside(before) {
            return None;
        }
        let spent =
            u8::from(matches!((d.kind.asker, d.kind.step, c), (Asker::Turn(Phase::Action), 0, Choice::Card(_))));
        let silvers = |s: &State| s.slot_of(id::SILVER).map_or(0, |k| s.count(Loc::Supply, k));
        // A token move changes a counter, and the step can run on to what was being asked.
        let paid = u16::from(c == Choice::PAY_DEBT);
        let coffers = u16::from(c == Choice::SPEND_COFFERS);
        let villager = u8::from(c.is_token_move(d.kind) && c == Choice::SPEND_VILLAGER);
        let (was, is) = (counters_to_come(before), counters_to_come(s));
        // Groom's pick of a Silver is among what it gives.
        let others = beside.gained_beside(id::SILVER, &[id::GROOM]);
        // Conclave's Action is `Beside`'s, which counts it when it comes: not as one to come.
        let (waited, waits) = beside.waiting;
        self.owing = is != Gives { actions: waits, ..Gives::default() };
        // The coins still to come count less the -1 coin token if it still lies there.
        let has = (
            s.turn.actions + spent + is.actions - waits,
            s.turn.buys,
            s.turn.coins + paid + super::coins_due(s, is.coins),
            silvers(s).saturating_sub(is.silvers),
        );
        let more = beside.added[before.turn.player.index()];
        let due = |priests: u16| {
            (
                before.turn.actions + was.actions - waited + gives.actions + called + villager + more.actions as u8
                    - beside.landed,
                before.turn.buys + gives.buys + more.buys as u8 - beside.landed_buys,
                before.turn.coins
                    + super::coins_due(before, was.coins + gives.coins + coffers + more.coins as u16 + gave + priests),
                silvers(before).saturating_sub(was.silvers + gives.silvers + others),
            )
        };
        let player = s.turn.player;
        // Priest played earlier in the turn pays for the trash of Scrap too.
        let most = due(*priests.end());
        (!priests.step_by(2).any(|n| has == due(n)))
            .then(|| format!("{player:?} has {has:?} Actions, Buys, coins and Silvers, {most:?} due"))
    }
}

/// What Way of the Goat and Way of the Butterfly owe, apart from the cards: the ask that follows
/// the choice, the card that leaves play for its pile and, after a return, a gain at exactly one
/// coin more. The cards of Way of the Butterfly are the ones the records hear of from here.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MovingWays {
    /// The card Way of the Butterfly would send back, while its offer is open.
    offered: Option<Slot>,
    owes: Option<Owes>,
    /// The kind sent back in the step, with its cards in the Supply and in play before it.
    back: Option<(Player, Slot, u8, u8)>,
    wrong: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Owes {
    /// Way of the Goat's card of a hand that has one.
    Trash,
    Offer,
    Gain(Cost),
}

impl MovingWays {
    /// One answer of an agent, in the state it was given in; the card a Way sends back at it, and
    /// whose it is.
    pub(super) fn see(
        &mut self,
        s: &State,
        d: Decision,
        c: Choice,
        named: Option<(Types, Cost)>,
    ) -> Option<(Player, Slot)> {
        self.back = None;
        let back = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 2, Choice::Card(id::WAY_OF_THE_HORSE)) => super::in_play_at_the_way(s),
            (Asker::Turn(_), 2, Choice::Card(id::WAY_OF_THE_GOAT)) => {
                self.owes = (s.size(Loc::Hand(d.subject)) > 0).then_some(Owes::Trash);
                None
            }
            (Asker::Turn(_), 2, Choice::Card(id::WAY_OF_THE_BUTTERFLY)) => {
                self.offered = super::in_play_at_the_way(s);
                self.owes = self.offered.map(|_| Owes::Offer);
                None
            }
            (Asker::Card(id::WAY_OF_THE_BUTTERFLY), 0, Choice::Mode(0) | Choice::Stop) => {
                let back = self.offered.take().filter(|_| c != Choice::Stop);
                // The cost at the gain, with the card out of play (Q-0390).
                self.owes = back.map(|k| Owes::Gain(super::prices::cost_without(s, k, k).plus(1)));
                back
            }
            _ => {
                self.answered(d, c, named);
                None
            }
        };
        self.back = back.map(|k| {
            let p = s.deciding_play().map_or(d.subject, |me| me.owner());
            (p, k, s.count(Loc::Supply, k), s.count(Loc::InPlay(p), k))
        });
        self.back.map(|(p, k, ..)| (p, k))
    }

    /// An answer to what one of the two Ways asked, the run loop's own too.
    pub(super) fn answered(&mut self, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Card(id::WAY_OF_THE_GOAT), 0, Choice::Card(_)) => self.owes = None,
            (Asker::Card(id::WAY_OF_THE_BUTTERFLY), 1, Choice::Card(_)) => {
                if self.owes.take() != named.map(|(_, cost)| Owes::Gain(cost)) {
                    self.wrong = Some("Way of the Butterfly gained a card that does not cost one more");
                }
            }
            _ => {}
        }
    }

    /// The first difference after the step from `before` to `s`.
    pub(super) fn stepped(&mut self, before: &State, s: &State) -> Option<String> {
        let next = s.decision().map(|d| (d.kind.asker, d.kind.step));
        let asks = |way, step| next == Some((Asker::Card(way), step));
        let same_turn = super::turn_goes_on(before, s);
        let returned = self.back.map(|b| before.pile_of(b.1));
        let gone = self.back.map(|b| b.1);
        if let Some((p, card, pile, played)) = self.back.take() {
            // With no gain made yet, the pile holds the card: what a gain brings can take another.
            let unmoved = !matches!(self.owes, Some(Owes::Gain(_))) || asks(id::WAY_OF_THE_BUTTERFLY, 1);
            if unmoved && same_turn && s.count(Loc::Supply, card) != pile + 1 {
                return Some("a card a Way sent back is not in its pile".to_string());
            }
            if same_turn && s.count(Loc::InPlay(p), card) + 1 != played {
                return Some("a card a Way sent back is still in play".to_string());
            }
        }
        let missing = match self.owes {
            Some(Owes::Trash) => !asks(id::WAY_OF_THE_GOAT, 0),
            Some(Owes::Offer) => !asks(id::WAY_OF_THE_BUTTERFLY, 0),
            Some(Owes::Gain(cost)) if !asks(id::WAY_OF_THE_BUTTERFLY, 1) => {
                // Read before the step, which can end the turn and with it a Highway's discount. The
                // card sent back lies on what its pile offered then, and costs one less.
                let cost_then =
                    |k| gone.map_or_else(|| before.cost_of(k), |gone| super::prices::cost_without(before, gone, k));
                let at_cost = |k| {
                    let there = before.in_supply(k) && before.count(Loc::Supply, k) > 0;
                    there && Some(before.pile_of(k)) != returned && cost_then(k) == cost
                };
                let found = before.kinds.slots().any(at_cost);
                if !found {
                    self.owes = None;
                }
                found
            }
            _ => false,
        };
        if missing {
            return Some(format!("a Way left {:?} unasked", self.owes));
        }
        self.wrong.map(str::to_string)
    }
}

/// Whether a First Mate is still asking for copies: it draws up to six in the step that leaves it
/// none to offer, which can be the step of a Hunting Lodge's new hand.
fn mate_waits(s: &State) -> bool {
    s.stack.as_slice().iter().any(|f| f.card() == Some(id::FIRST_MATE))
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

/// Whether a Groom has still to give what the card it gained brings: it has a frame on the stack
/// besides the one that asks for a card now.
fn groom_waits(s: &State) -> bool {
    let asking = usize::from(s.decision().is_some_and(|d| d.kind.asker == Asker::Card(id::GROOM)));
    let groom = |f: &&Frame| f.card() == Some(id::GROOM);
    s.stack.as_slice().iter().filter(groom).count() > asking
}

/// The Horses the record has counted that are still in the pile: one for each time Supplies is
/// still to follow its instructions, two for Paddock, and each Horse gain the engine has planned.
fn horses_to_come(s: &State) -> u8 {
    let horse = s.slot_of(id::HORSE);
    let to_come = |f: &Frame| match f {
        Frame::Engine(EngineFrame::Playing { me, follow, .. }) => match s.id(me.card()) {
            id::SUPPLIES => *follow,
            id::PADDOCK => 2 * follow,
            _ => 0,
        },
        Frame::Engine(EngineFrame::Step(Step::Gain { card, .. })) => u8::from(Some(*card) == horse),
        _ => 0,
    };
    s.stack.as_slice().iter().map(to_come).sum()
}

/// The Actions, coins and Silver gains that are planned, or a Paddock or Hunting Lodge has still to
/// follow. The record counts them with the play or the pick, and a gain's window or the Lodge's own
/// question can ask before they happen.
fn counters_to_come(s: &State) -> Gives {
    let silver = s.slot_of(id::SILVER);
    let empty = super::empty_piles(s) as u8;
    let mut to_come = Gives::default();
    for f in s.stack.as_slice() {
        match *f {
            Frame::Engine(EngineFrame::Step(Step::Counter(Counter::Actions(n)))) => to_come.actions += n,
            Frame::Engine(EngineFrame::Step(Step::Counter(Counter::Coins(n)))) => to_come.coins += u16::from(n),
            Frame::Engine(EngineFrame::Step(Step::Gain { card, .. })) => {
                to_come.silvers += u8::from(Some(card) == silver)
            }
            Frame::Engine(EngineFrame::Playing { me, follow, .. }) if s.id(me.card()) == id::PADDOCK => {
                to_come.actions += follow * empty;
                to_come.coins += 2 * u16::from(follow);
            }
            Frame::Engine(EngineFrame::Playing { me, follow, .. }) if s.id(me.card()) == id::HUNTING_LODGE => {
                to_come.actions += 2 * follow;
            }
            _ => {}
        }
    }
    to_come
}
