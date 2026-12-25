//! The self-check's record of the borders of a turn's phases (`docs/rules/turn-structure.md`, 4 to 6,
//! 8.5 and 10): when a Buy phase ends and the Action phase comes back, what each end is offered to,
//! what hears a card leave play, and what stands before a turn's first decision. Written from the rule
//! documents, and read from the public log and the decisions alone, not from the engine's stack,
//! flags or pending effects. What a card gives, and the hand a turn opens with, are other records'.

use crate::decision::{Asker, Choice, Decision};
use crate::frame::Auto;
use crate::ids::{id, info, CardId, Player, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Verb};
use crate::zones::Loc;

use super::{has_landscape, is_landscape};

/// Games with a card of the borders, and how often each border was met. Printed only when a game had
/// one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Borders {
    pub games: u64,
    /// Returns to the Action phase, and those after another one in the same turn.
    pub returns: u64,
    pub again: u64,
    /// Ends of a Buy phase at which a Wine Merchant was offered.
    pub offered: u64,
    /// Treasuries discarded from play whose owner was asked, and turns with one in play that a Victory
    /// card kept from asking.
    pub asked: u64,
    pub kept_off: u64,
    /// Turns that opened with a card out of the trash, and Donates made.
    pub shamans: u64,
    pub donates: u64,
    /// Steps after a Snowy Village in its turn.
    pub snowed: u64,
}

impl Borders {
    pub(super) fn absorb(&mut self, later: &Borders) {
        let Borders { games, returns, again, offered, asked, kept_off, shamans, donates, snowed } = *later;
        self.games += games;
        self.returns += returns;
        self.again += again;
        self.offered += offered;
        self.asked += asked;
        self.kept_off += kept_off;
        self.shamans += shamans;
        self.donates += donates;
        self.snowed += snowed;
    }
}

impl Opening {
    /// Donates made as far as the log can show them.
    fn logged(self) -> u8 {
        self.donated + u8::from(self.all_in_hand)
    }
}

/// The return a Villa owes: it is made at a moment the log shows only if the Villa moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Back {
    #[default]
    No,
    /// A Villa was gained in the Buy phase, and its effect has not shown yet.
    Owed,
    /// It has gone to the hand: what is gained from here on is gained in the Action phase.
    Shown,
}

/// Whether the turn's player gained a Victory card in a Buy phase of the turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Victory {
    #[default]
    No,
    Yes,
    /// The log does not say in which phase.
    Unknown,
}

/// One turn as far as it has gone.
#[derive(Clone, Copy, Debug, Default)]
struct Turn {
    number: u16,
    /// The phase of the latest decision of the turn's structure.
    at: Phase,
    back: Back,
    returned: u64,
    victory: Victory,
    /// An Event or a Project was bought: no Treasure for the rest of the turn.
    event: bool,
    /// A decision about Treasures has come since the latest Action phase.
    treasures: bool,
    /// The Buy phase is over, its window open or to come; and its Wine Merchants were declined.
    ending: bool,
    declined: bool,
    /// Treasuries discarded from play whose question has not been answered.
    unasked: u8,
    /// The rest of the cards in play go at once, by the choice of their player.
    rest: bool,
    /// A Snowy Village's instructions were followed.
    snow: bool,
    /// The latest play is a Snowy Village whose Way choice is open.
    snow_way: bool,
    /// What the turn has done before its first decision; `None` once that has come.
    opening: Option<Opening>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Opening {
    /// Every card of the turn's player but those kept elsewhere is in the hand: the first Donate takes
    /// none, and the log says nothing of it.
    all_in_hand: bool,
    /// Cards gained from the trash.
    taken: u8,
    donated: u8,
    /// Shaman's rule was taken first, with nothing in the trash for it.
    for_nothing: bool,
    /// A card was played or called, which may gain from the trash too.
    played: bool,
}

#[derive(Clone, Debug)]
pub(super) struct BorderRecord {
    pub(super) counts: Borders,
    turn: Turn,
    /// Donates each player bought since their latest turn began.
    donates: [u8; Player::COUNT],
}

const CARDS: [CardId; 6] = [id::VILLA, id::WINE_MERCHANT, id::TREASURY, id::SNOWY_VILLAGE, id::SHAMAN, id::DONATE];

/// Where a decision stands in a step: the one it answers, one the run loop answered, the one it ends at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    First,
    Within,
    Last,
}

fn rank(phase: Phase) -> u8 {
    match phase {
        Phase::Start => 0,
        Phase::Action => 1,
        Phase::Treasure => 2,
        Phase::Buy => 3,
        Phase::Night => 4,
        Phase::Cleanup => 5,
    }
}

fn holds(s: &State, at: Loc, c: CardId) -> u8 {
    s.slot_of(c).map_or(0, |k| s.count(at, k))
}

/// Shaman's rule acts: its card is in the game, and not only as Way of the Mouse's.
fn shaman(s: &State) -> bool {
    s.slot_of(id::SHAMAN).is_some_and(|k| s.landscapes.mouse != Some(k))
}

/// The trash holds a card Shaman's rule can take.
fn takeable(s: &State) -> bool {
    s.kinds.slots().any(|k| {
        let cost = s.cost_of(k);
        s.count(Loc::Trash, k) > 0 && cost.coins <= 6 && !cost.potion && cost.debt == 0
    })
}

fn offers(s: &State, c: CardId) -> bool {
    s.decision().is_some_and(|d| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 1)))
        && s.legal().contains(Choice::Card(c))
}

/// One step of the game: the state before and after it, its choice, the choices the run loop made in it,
/// and its log, of which the first `own` entries came before the turn that began in it, if one did.
pub(super) struct Step<'a> {
    pub(super) before: &'a State,
    pub(super) s: &'a State,
    pub(super) d: Decision,
    pub(super) c: Choice,
    pub(super) autos: &'a [Auto],
    pub(super) log: &'a [Entry],
    pub(super) own: usize,
    /// The entry of the play whose instructions an Enchantress replaces (`replaced`).
    pub(super) other: Option<usize>,
}

impl Step<'_> {
    /// The coins left as a turn ends in the step: those before it less the price of what it bought.
    fn left(&self) -> u16 {
        let price = match (self.d.kind.asker, self.d.kind.step, self.c) {
            (Asker::Turn(Phase::Buy), 0, Choice::Card(c)) if is_landscape(c) => info(c).cost,
            (Asker::Turn(Phase::Buy), 0, Choice::Card(c)) => self.before.slot_of(c).map(|k| self.before.cost_of(k)),
            // Asked how to pay, which comes when both ways are open: coins, or an Action trashed.
            (Asker::Card(id::ANIMAL_FAIR), 0, Choice::Mode(0)) => {
                self.before.slot_of(id::ANIMAL_FAIR).map(|k| self.before.cost_of(k))
            }
            // Another card's or Event's question may take coins of its own (Asceticism): nothing is judged.
            (Asker::Card(_), _, _) => return 0,
            (_, _, Choice::PAY_DEBT) => return self.before.turn.coins - 1,
            _ => None,
        };
        let (had, price) = (self.before.turn.coins, u16::from(price.unwrap_or_default().coins));
        // A purchase the coins do not cover was paid for with the Action.
        had.checked_sub(price).unwrap_or(had)
    }

    /// Whether `p` begins the turn that began in the step with an empty deck and discard pile. A hand drawn
    /// in the step is read off the log.
    fn all_in_hand(&self, p: Player) -> bool {
        let piles = |s: &State| s.size(Loc::Deck(p)) + s.size(Loc::Discard(p));
        if p != self.before.turn.player {
            return piles(self.before) == 0;
        }
        let drawn = |e: &&Entry| matches!(e, Entry::Moved { player, verb: Verb::Draw, .. } if *player == p);
        let hand = self.log[..self.own].iter().rev().take_while(drawn).count();
        hand == usize::from(piles(self.before) + self.before.size(Loc::Hand(p)) + self.before.size(Loc::InPlay(p)))
    }

    fn goes_on(&self) -> bool {
        self.s.turn.number == self.before.turn.number && self.s.status().over().is_none()
    }
}

impl BorderRecord {
    /// The record of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<BorderRecord> {
        let at = s.turn.phase;
        CARDS.iter().any(|&c| s.slot_of(c).is_some() || has_landscape(s, c)).then(|| BorderRecord {
            counts: Borders { games: 1, ..Default::default() },
            turn: Turn { number: s.turn.number, at, treasures: at == Phase::Treasure, ..Turn::default() },
            donates: [0; Player::COUNT],
        })
    }

    /// The first difference after the step.
    pub(super) fn differs(&mut self, step: &Step<'_>) -> Option<String> {
        self.step(step).err().map(|e| format!("turn {}: {e}", self.turn.number))
    }

    fn step(&mut self, t: &Step<'_>) -> Result<(), String> {
        let (before, s) = (t.before, t.s);
        if self.turn.snow && t.goes_on() {
            self.counts.snowed += 1;
            if s.turn.actions > before.turn.actions {
                let (was, is) = (before.turn.actions, s.turn.actions);
                return Err(format!("{is} Actions after {was}, with a Snowy Village played before"));
            }
        }
        // A token moved answers nothing, and the step may go on from there.
        if !t.c.is_token_move(t.d.kind) {
            self.answer(t);
        }
        self.left_play(t)?;
        self.acts(t)?;
        self.carried(t)?;
        self.snows(t)?;
        let points = std::iter::once((t.d, before.turn.number)).chain(t.autos.iter().map(|a| (a.decision, a.number)));
        for (i, (d, number)) in points.enumerate() {
            self.point(t, d, number, if i == 0 { At::First } else { At::Within })?;
            // The answer to `t.d` was read by `answer`.
            let stops = i > 0 && t.autos[i - 1].choice == Choice::Stop;
            if stops && (d.kind.asker, d.kind.step) == (Asker::Turn(Phase::Buy), 0) {
                (self.turn.ending, self.turn.declined) = (true, false);
            }
        }
        match s.decision() {
            Some(d) => self.point(t, d, s.turn.number, At::Last)?,
            None => self.close(t)?,
        }
        self.offered(t)
    }

    /// The choice the step began with.
    fn answer(&mut self, t: &Step<'_>) {
        let turn = &mut self.turn;
        let was_offered = |c| offers(t.before, c);
        match (t.d.kind.asker, t.d.kind.step, t.c) {
            (Asker::Turn(Phase::Cleanup), 0, Choice::Stop) => turn.rest = true,
            (Asker::Turn(Phase::Buy), 0, Choice::Stop) => (turn.ending, turn.declined) = (true, false),
            (Asker::Turn(Phase::Cleanup), 1, Choice::Card(id::TREASURY) | Choice::Stop)
                if was_offered(id::TREASURY) =>
            {
                turn.unasked -= 1;
            }
            (Asker::Turn(_), 1, Choice::Stop) if was_offered(id::WINE_MERCHANT) => turn.declined = true,
            (Asker::Turn(_), 2, c) if turn.snow_way => {
                turn.snow_way = false;
                turn.snow |= c == Choice::Stop;
            }
            (Asker::Turn(Phase::Start), 1, Choice::Card(id::SHAMAN)) if !takeable(t.before) => {
                turn.opening.iter_mut().for_each(|o| o.for_nothing = true);
            }
            _ => {}
        }
    }

    /// A card picked in Clean-up is discarded from play once, and the others stay there; no question
    /// comes about a Treasury that has not gone.
    fn left_play(&mut self, t: &Step<'_>) -> Result<(), String> {
        let p = t.before.turn.player;
        let gone = |c: CardId| {
            let left = |e: &&Entry| matches!(e, Entry::Moved { player, verb: Verb::Discard, cards, .. } if *player == p && cards[..] == [c]);
            t.log[..t.own].iter().filter(left).count()
        };
        if t.d.kind.asker != Asker::Turn(Phase::Cleanup) {
            return Ok(());
        }
        let picked = match (t.d.kind.step, t.c) {
            (0, Choice::Card(c)) => Some(c),
            _ => None,
        };
        if let Some(c) = picked {
            let (had, has) = (holds(t.before, Loc::InPlay(p), c), holds(t.s, Loc::InPlay(p), c));
            if gone(c) != 1 || t.goes_on() && has + 1 != had {
                return Err(format!(
                    "{} picked in Clean-up left play {} times, {had} then {has}: {:?}",
                    c.name(),
                    gone(c),
                    t.log
                ));
            }
        }
        // Beside a pick: as a possessed turn ends, what was trashed in it goes to the discard pile too.
        let treasuries = if picked.is_some() { gone(id::TREASURY) } else { 0 };
        if treasuries != usize::from(picked == Some(id::TREASURY)) {
            return Err(format!("{treasuries} Treasuries left play, picked {picked:?}"));
        }
        if treasuries == 1 {
            match self.turn.victory {
                Victory::No => {
                    self.turn.unasked += 1;
                    self.counts.asked += 1;
                }
                Victory::Yes => return Err("a Treasury asked about after a Victory card".to_string()),
                Victory::Unknown if offers(t.s, id::TREASURY) => self.turn.unasked += 1,
                Victory::Unknown => {}
            }
        }
        Ok(())
    }

    /// What the log shows of the turn the step began in, and of the start of the latest one.
    fn acts(&mut self, t: &Step<'_>) -> Result<(), String> {
        let p = t.before.turn.player;
        // Nothing but a window of its start stands between the end of the Action phase and the first
        // decision about Treasures.
        let starts = (t.d.kind.asker, t.d.kind.step, t.c) == (Asker::Turn(Phase::Action), 0, Choice::Stop);
        let to_hand = holds(t.s, Loc::Hand(p), id::VILLA) > holds(t.before, Loc::Hand(p), id::VILLA);
        let turn = &mut self.turn;
        let buying = starts || matches!(turn.at, Phase::Treasure | Phase::Buy);
        for e in &t.log[..t.own] {
            match e {
                Entry::Bought { player, event } => {
                    turn.event = true;
                    self.donates[player.index()] += u8::from(*event == id::DONATE);
                }
                Entry::Moved { player, verb: Verb::Gain | Verb::GainFromTrash, cards, .. }
                    if *player == p && buying =>
                {
                    if cards.iter().any(|&c| info(c).types.has(Types::VICTORY)) {
                        turn.victory = match (turn.back, turn.victory) {
                            (Back::No, _) | (_, Victory::Yes) => Victory::Yes,
                            (Back::Owed, _) => Victory::Unknown,
                            (Back::Shown, was) => was,
                        };
                    }
                    if cards.contains(&id::VILLA) && turn.back == Back::No {
                        (turn.back, turn.ending, turn.declined) = (Back::Owed, true, false);
                    }
                }
                Entry::Moved { player, verb: Verb::TakeMoved, cards, .. }
                    if *player == p && turn.back == Back::Owed && cards[..] == [id::VILLA] && to_hand =>
                {
                    turn.back = Back::Shown;
                }
                _ => {}
            }
        }
        if turn.opening.is_some() {
            // A turn nobody chooses in can pass whole in the step after this one: its start is not this one's.
            let ends = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. });
            let own = &t.log[..t.own];
            match own.iter().position(ends) {
                Some(end) => self.opening(t.s, p, &own[..end], false)?,
                None if t.s.turn.number > t.before.turn.number + 1 => {}
                None => self.opening(t.s, p, own, false)?,
            }
        }
        Ok(())
    }

    /// A step that brings the Action phase back and does nothing else: the price and one Buy are gone if it
    /// began with the purchase, one Action has come, and all else the turn had is there.
    fn carried(&self, t: &Step<'_>) -> Result<(), String> {
        let (was, is) = (&t.before.turn, &t.s.turn);
        let villa = |v: Verb| {
            let of =
                |e: &&Entry| matches!(e, Entry::Moved { verb, cards, .. } if *verb == v && cards[..] == [id::VILLA]);
            t.log.iter().filter(of).count()
        };
        let bought = (t.d.kind.asker, t.d.kind.step, t.c) == (Asker::Turn(Phase::Buy), 0, Choice::Card(id::VILLA));
        let its_window = |d: Decision, c: Choice| {
            matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 1)) && c == Choice::Card(id::VILLA)
        };
        let alone = villa(Verb::Gain) == usize::from(bought)
            && t.log.len() == villa(Verb::Gain) + 1
            && t.autos.iter().all(|a| its_window(a.decision, a.choice));
        let returned = self.turn.back == Back::Shown && villa(Verb::TakeMoved) == 1;
        if !returned || !alone || !(bought || its_window(t.d, t.c)) || !t.goes_on() {
            return Ok(());
        }
        let price = t.before.slot_of(id::VILLA).map_or(0, |k| u16::from(t.before.cost_of(k).coins));
        let paid = if bought { (price, 1) } else { (0, 0) };
        let due = (was.coins - paid.0, was.buys - paid.1, was.actions + u8::from(!self.turn.snow));
        let has = (is.coins, is.buys, is.actions);
        (has == due).then_some(()).ok_or_else(|| format!("{has:?} coins, Buys and Actions after a Villa, {due:?} due"))
    }

    /// The instructions of a Snowy Village: four Actions, and none after them.
    fn snows(&mut self, t: &Step<'_>) -> Result<(), String> {
        let p = t.before.turn.player;
        let plays = |e: &Entry| match e {
            Entry::Played { player, card, .. } if *player == p => Some(*card),
            _ => None,
        };
        let mut played = t.log[..t.own].iter().enumerate().filter_map(|(i, e)| plays(e).map(|c| (i, c))).peekable();
        let (mut any, mut only) = (played.peek().is_some(), true);
        let was = self.turn.snow;
        // Only the latest play can still be asked about: a question ends the step.
        let asks = t.s.decision().is_some_and(|d| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 2)));
        while let Some((i, card)) = played.next() {
            self.turn.snow_way = card == id::SNOWY_VILLAGE && asks && played.peek().is_none();
            let follows = card == id::SNOWY_VILLAGE && !self.turn.snow_way && t.other != Some(i);
            self.turn.snow |= follows;
            only &= follows;
        }
        any &= !t.before.has_way();
        if !any || !only || was || !t.goes_on() {
            return Ok(());
        }
        let spent = u8::from((t.d.kind.asker, t.d.kind.step) == (Asker::Turn(Phase::Action), 0));
        let (has, due) = (t.s.turn.actions, t.before.turn.actions - spent + 4);
        (has == due).then_some(()).ok_or_else(|| format!("{has} Actions after the first Snowy Village, {due} due"))
    }

    /// A decision `d` of turn `number`.
    fn point(&mut self, t: &Step<'_>, d: Decision, number: u16, at: At) -> Result<(), String> {
        let s = t.s;
        if number != self.turn.number {
            self.close(t)?;
            self.turn = Turn { number, opening: Some(Opening::default()), ..Turn::default() };
            if let Some(o) = &mut self.turn.opening {
                o.all_in_hand = t.all_in_hand(s.turn.player);
            }
            // Of a turn that is over within the step, the log does not say what was its own.
            if number == s.turn.number {
                self.opening(s, s.turn.player, &t.log[t.own..], true)?;
            }
        }
        let (Asker::Turn(phase), 0) = (d.kind.asker, d.kind.step) else { return Ok(()) };
        if phase == Phase::Start {
            return Ok(());
        }
        let was = self.turn.at;
        let returns = self.turn.back != Back::No;
        // The decision the step began with was judged when it came.
        if at == At::First && (returns || was == phase) {
            return Ok(());
        }
        if was == phase && !returns {
            return if at == At::Last && phase == Phase::Treasure { self.treasures(s, phase) } else { Ok(()) };
        }
        if returns {
            if phase != Phase::Action {
                return Err(format!("{phase:?} after a Villa gained in the Buy phase"));
            }
            self.window_closed(t, number)?;
            self.counts.returns += 1;
            self.counts.again += u64::from(self.turn.returned > 0);
            self.turn.returned += 1;
            self.turn.back = Back::No;
        } else if rank(phase) < rank(was) {
            return Err(format!("{phase:?} after {was:?} with no Villa gained in the Buy phase"));
        } else if was == Phase::Start && phase != Phase::Action {
            return Err(format!("the turn begins with {phase:?}"));
        } else if rank(phase) > rank(Phase::Buy) && rank(was) <= rank(Phase::Buy) {
            self.window_closed(t, number)?;
        }
        if was == Phase::Start {
            self.opened(t, number)?;
        }
        if phase == Phase::Action {
            self.turn.treasures = false;
        }
        self.turn.at = phase;
        self.turn.treasures |= phase == Phase::Treasure;
        if at == At::Last {
            self.treasures(s, phase)?;
        }
        Ok(())
    }

    /// Treasures at the turn's own decision: every one in hand, in the first Buy phase and after a
    /// return, and none once an Event or a Project was bought.
    fn treasures(&self, s: &State, phase: Phase) -> Result<(), String> {
        let p = s.turn.player;
        let of_hand = |c: CardId| {
            s.slot_of(c).is_some_and(|k| s.count(Loc::Hand(p), k) > 0 && s.types_of(k).has(Types::TREASURE))
        };
        let legal = s.legal();
        let named = |c: &Choice| matches!(c, Choice::Card(c) if !is_landscape(*c));
        match phase {
            Phase::Treasure if self.turn.event && legal.as_slice().iter().any(named) => {
                Err("a Treasure offered after an Event".to_string())
            }
            Phase::Treasure | Phase::Buy if !self.turn.event && (phase == Phase::Treasure || !self.turn.treasures) => {
                let held = s.kinds.slots().map(|k| s.id(k)).find(|&c| of_hand(c));
                let missing = held.filter(|&c| phase == Phase::Buy || !legal.contains(Choice::Card(c)));
                missing.map_or(Ok(()), |c| {
                    Err(format!(
                        "{} in hand and not offered as a Treasure: {phase:?}, {:?}",
                        c.name(),
                        legal.as_slice()
                    ))
                })
            }
            _ => Ok(()),
        }
    }

    /// The window of the end of a Buy phase has closed: no Wine Merchant that could go was passed over.
    fn window_closed(&mut self, t: &Step<'_>, number: u16) -> Result<(), String> {
        let p = t.before.turn.player;
        let coins = if number == t.s.turn.number { t.s.turn.coins } else { t.left() };
        let waits = holds(t.s, Loc::Tavern(p), id::WINE_MERCHANT);
        let missed = self.turn.ending && !self.turn.declined && coins >= 2 && waits > 0;
        (self.turn.ending, self.turn.declined) = (false, false);
        if missed {
            return Err(format!("a Buy phase ended with {coins} coins and {waits} Wine Merchants not asked about"));
        }
        Ok(())
    }

    /// The turn is over.
    fn close(&mut self, t: &Step<'_>) -> Result<(), String> {
        if self.turn.number != t.before.turn.number {
            return Ok(());
        }
        if self.turn.back != Back::No {
            return Err("the turn ended after a Villa gained in its Buy phase".to_string());
        }
        let p = t.before.turn.player;
        self.window_closed(t, t.s.turn.number + 1)?;
        // Those a Way or a trash took out of play in the step are not discarded.
        let elsewhere = |e: &Entry| match e {
            Entry::Moved { player, verb, cards, .. } if *player == p => match verb {
                Verb::LeavePlay | Verb::TrashThis | Verb::ReturnFromPlay | Verb::SetAsidePlayed => {
                    cards.iter().filter(|&&c| c == id::TREASURY).count() as u8
                }
                _ => 0,
            },
            _ => 0,
        };
        let gone: u8 = t.log[..t.own].iter().map(elsewhere).sum();
        let left = holds(t.before, Loc::InPlay(p), id::TREASURY).saturating_sub(gone);
        let picked = u8::from(
            (t.d.kind.asker, t.d.kind.step, t.c) == (Asker::Turn(Phase::Cleanup), 0, Choice::Card(id::TREASURY)),
        );
        self.counts.kept_off += u64::from(self.turn.victory == Victory::Yes && left > 0);
        if self.turn.victory == Victory::No && !self.turn.rest && left > picked {
            return Err(format!("{left} Treasuries went from play with nobody asked"));
        }
        Ok(())
    }

    /// After the step: a question stands about the Treasury that has just gone, and the windows offer
    /// nothing that has no reason to be there.
    fn offered(&mut self, t: &Step<'_>) -> Result<(), String> {
        let asks = offers(t.s, id::TREASURY) && t.s.turn.phase == Phase::Cleanup;
        let due = self.turn.unasked > 0;
        if asks != due {
            return Err(format!("a Treasury may go back: asked {asks}, due {due}, {:?}", self.turn.victory));
        }
        if offers(t.s, id::WINE_MERCHANT) {
            if !self.turn.ending || self.turn.declined {
                return Err(format!("a Wine Merchant offered: {:?}", self.turn));
            }
            self.counts.offered += u64::from(!offers(t.before, id::WINE_MERCHANT));
        }
        Ok(())
    }

    /// Entries of the start of the turn of `p`: the Donates come first, one for each bought, and Shaman's
    /// gain once.
    fn opening(&mut self, s: &State, p: Player, log: &[Entry], first: bool) -> Result<(), String> {
        let owed = self.donates[p.index()];
        let Some(o) = &mut self.turn.opening else { return Ok(()) };
        for (i, e) in log.iter().enumerate() {
            match e {
                Entry::Played { .. } => o.played = true,
                Entry::Moved { verb: Verb::PilesToHand, .. } => {
                    if o.donated == owed || o.taken > 0 || o.played {
                        return Err(format!("a Donate too many of {owed} or too late: {o:?}"));
                    }
                    o.donated += 1;
                }
                Entry::Moved { verb: Verb::GainFromTrash, cards, .. } if shaman(s) => {
                    o.taken += cards.len() as u8;
                    if o.logged() < owed && many(s, p) {
                        return Err(format!("{cards:?} gained from the trash before the {owed} Donates: {o:?}"));
                    }
                    if o.taken > 1 && !o.played {
                        return Err(format!("{} cards gained from the trash as the turn starts", o.taken));
                    }
                }
                _ if i == 0 && first && o.logged() < owed && many(s, p) => {
                    return Err(format!("{e:?} before {owed} Donates"));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The first Action decision of turn `number` has come.
    fn opened(&mut self, t: &Step<'_>, number: u16) -> Result<(), String> {
        let Some(o) = self.turn.opening.take() else { return Ok(()) };
        // A turn that began and ended within the step: the run loop answered its decisions.
        let auto = t.autos.iter().find(|a| a.number == number).map(|a| a.player);
        let p = if number == t.s.turn.number { t.s.turn.player } else { auto.unwrap_or(t.before.turn.player) };
        let owed = std::mem::take(&mut self.donates[p.index()]);
        if number != t.s.turn.number {
            return Ok(());
        }
        if o.donated > owed || o.logged() < owed && many(t.s, p) {
            return Err(format!("{} Donates at the start of the turn, {owed} bought", o.donated));
        }
        if shaman(t.s) && o.taken == 0 && !o.for_nothing && takeable(t.s) {
            return Err("nothing gained as the turn starts from a trash that has a card for it".to_string());
        }
        self.counts.shamans += u64::from(shaman(t.s) && o.taken > 0);
        self.counts.donates += u64::from(o.donated);
        Ok(())
    }
}

/// `p` has more cards than one hand after a Donate, so each of several had cards to take to the hand:
/// the log says nothing of a move of no card.
fn many(s: &State, p: Player) -> bool {
    s.size(Loc::Hand(p)) + s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)) > 6
}
