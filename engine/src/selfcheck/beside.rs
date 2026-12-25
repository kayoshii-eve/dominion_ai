//! What comes in a step beside the card another record counts. A gain or a trash opens a window, in
//! which other effects move the same card on (Watchtower, Tracker, Trappers' Lodge) or more cards (Sewers), and each
//! of those moves opens the next. So every act of the public log is given its cause here, once: the card
//! whose question named the moved card, or the trigger, Boon or Hex that is still open and makes
//! such a move. What has no cause is an instruction of the card in play.
//!
//! The moves and counters of the Boons and Hexes received, what a card they trash or gain does, the
//! Gold a Market Square, a Tunnel or a gained Skulk brings, and Conclave's Action are taken out of
//! the log the other records read, and added here (`docs/rules/cards/nocturne.md`). The rest stays
//! in it: a record that counts a hand, a pile or a run of gains asks here what caused each.
//! Forum's Buy, which its own gain brings beside whatever gained it, is counted here too.

use std::borrow::Cow;

use super::moved_b::PUTTERS;
use super::Asked;
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Player, Types, HEXES};
use crate::state::State;
use crate::turn::{About, When, Window};
use crate::turn::{Counter, EngineFrame, Step};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// One kind of move a Boon or Hex makes, in the order it makes them.
#[derive(Clone, Copy, Debug)]
struct Moves {
    verb: Verb,
    most: u16,
    /// The one card it can be of.
    card: Option<CardId>,
    /// What each card moved adds to the hand, and to deck and discard pile together.
    hand: i64,
    left: i64,
    /// It is made whenever there is a card to move.
    required: bool,
}

const fn moves(verb: Verb, most: u16, hand: i64, left: i64) -> Moves {
    Moves { verb, most, card: None, hand, left, required: false }
}

const fn gain(card: CardId) -> Moves {
    Moves { card: Some(card), required: true, ..moves(Verb::Gain, 1, 0, 1) }
}

const fn draw(n: u16) -> Moves {
    Moves { required: true, ..moves(Verb::Draw, n, 1, -1) }
}

const ANY_NUMBER: u16 = u16::MAX;

/// The moves of each Boon and Hex that takes a card out of or into a hand, a deck, a discard pile
/// or the trash. The others show or shuffle cards, or move them between deck and discard pile.
const MOVES: [(CardId, &[Moves]); 14] = [
    (id::THE_EARTHS_GIFT, &[moves(Verb::Discard, 1, -1, 1), moves(Verb::Gain, 1, 0, 1)]),
    (id::THE_FLAMES_GIFT, &[moves(Verb::Trash, 1, -1, 0)]),
    (id::THE_MOUNTAINS_GIFT, &[gain(id::SILVER)]),
    (id::THE_SEAS_GIFT, &[draw(1)]),
    (id::THE_SKYS_GIFT, &[moves(Verb::DiscardTogether, 3, -1, 1), Moves { required: false, ..gain(id::GOLD) }]),
    (id::THE_SWAMPS_GIFT, &[gain(id::WILL_O_WISP)]),
    (id::THE_WINDS_GIFT, &[draw(2), moves(Verb::DiscardTogether, 2, -1, 1)]),
    (id::FEAR, &[moves(Verb::Discard, 1, -1, 1)]),
    (id::GREED, &[gain(id::COPPER)]),
    (id::HAUNTING, &[moves(Verb::Topdeck, 1, -1, 1)]),
    (id::LOCUSTS, &[moves(Verb::TrashFromDeck, 1, 0, -1), moves(Verb::Gain, 1, 0, 1)]),
    (id::PLAGUE, &[Moves { hand: 1, left: 0, ..gain(id::CURSE) }]),
    (id::POVERTY, &[moves(Verb::DiscardTogether, ANY_NUMBER, -1, 1)]),
    (id::WAR, &[moves(Verb::Trash, 1, 0, -1)]),
];

/// The moves of an effect that a choice in a window starts: the Reactions that bring a Gold.
const MARKET_SQUARE: &[Moves] =
    &[Moves { card: Some(id::MARKET_SQUARE), ..moves(Verb::Discard, 1, -1, 1) }, gain(id::GOLD)];
const TUNNEL: &[Moves] = &[Moves { card: Some(id::TUNNEL), ..moves(Verb::RevealDiscarded, 1, 0, 0) }, gain(id::GOLD)];

/// The moves a card makes when it is trashed (`docs/rules/cards/dark_ages.md`).
const TRASHED: [(CardId, Moves); 8] = [
    (id::SIR_VANDER, gain(id::GOLD)),
    (id::CRUMBLING_CASTLE, gain(id::SILVER)),
    (id::RATS, Moves { required: false, ..draw(1) }),
    (id::CULTIST, Moves { required: false, ..draw(3) }),
    (id::CULTIST, Moves { required: false, ..draw(3) }),
    (id::SQUIRE, moves(Verb::Gain, 1, 0, 1)),
    (id::CATACOMBS, moves(Verb::Gain, 1, 0, 1)),
    (id::HUNTING_GROUNDS, moves(Verb::Gain, 3, 0, 1)),
];

/// What was added to a player's hand, to deck and discard pile together, and to the counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Added {
    pub(super) actions: i64,
    pub(super) buys: i64,
    pub(super) coins: i64,
    pub(super) hand: i64,
    pub(super) left: i64,
    /// The -1 Card token took a card of the gift's draw.
    pub(super) token: bool,
    /// Coins of a Nomads the gift gained or trashed, The Flame's Gift's choice apart, which the
    /// start-of-turn record reads itself. `coins` leaves them out: most records read Nomads' from
    /// `villages::gave`.
    pub(super) nomads: i64,
}

/// A Boon or Hex received, an effect a choice in a window started, or a card trashed or gained that
/// brings another, with the moves it has still to make.
#[derive(Clone, Debug)]
struct Open {
    by: CardId,
    player: Player,
    to_come: Vec<Moves>,
    /// Its place in `Beside::of_turn`; `None` for a card no Boon or Hex gained.
    place: Option<usize>,
    /// Its moves are taken out of the log and added here; else they stay there.
    taken: bool,
    /// A trash began it, or an effect that one began.
    of_trash: bool,
    /// The Hexes still being followed under which it came, a bit each.
    under: u16,
}

/// An answer to the card `by` that names a card. `trash`: the answer trashes it.
#[derive(Clone, Copy, Debug)]
struct Pick {
    by: CardId,
    card: CardId,
    trash: bool,
    turn: u16,
}

/// Whether `by` gains or trashes `cards` without a question that names them. Every other gain and
/// trash of an effect that can move any card answers one.
fn unasked(by: CardId, verb: Verb, cards: &[CardId]) -> bool {
    let all = |of: &[CardId]| cards.iter().all(|c| of.contains(c));
    match (verb, by) {
        (Verb::Trash, _) => by == id::WAR,
        (Verb::Gain, id::HUNTING_GROUNDS | id::SPRAWLING_CASTLE) => all(&[id::DUCHY, id::ESTATE]),
        (Verb::Gain, _) => false,
        _ => true,
    }
}

/// Whether `by` moves a card just gained, by an answer.
fn moves_on(by: CardId) -> bool {
    matches!(by, id::WATCHTOWER | id::TRAPPERS_LODGE) || PUTTERS.contains(&by)
}

/// The bit of a Hex in a set of them; none for another card.
fn hex_bit(card: CardId) -> u16 {
    HEXES.iter().position(|&h| h == card).map_or(0, |i| 1 << i)
}

#[derive(Clone, Debug, Default)]
pub(super) struct Beside {
    /// What came in the step in progress, by player; the cards gained; and the cards Locusts and
    /// War trashed.
    pub(super) added: [Added; Player::COUNT],
    /// The cards each player has picked for a Frigate that the log has not shown discarded, and
    /// whether the pick that ends the cut can be the step's own choice, before all else in it.
    cutting: [u16; Player::COUNT],
    cut_first: bool,
    /// How many cards Frigates took out of each hand in the step.
    pub(super) cut: [u16; Player::COUNT],
    /// The draws of Monkey and Road Network taken by the run loop's own answers of the step: the turn,
    /// the player who draws and the card.
    drawing: Vec<(u16, Player, CardId)>,
    pub(super) gained: Vec<CardId>,
    pub(super) trashed: [u64; Player::COUNT],
    /// The River's Gifts received in the turn the step began in.
    pub(super) rivers: [u16; Player::COUNT],
    /// What each Boon and Hex of the turn in progress has added so far, in the order received.
    pub(super) of_turn: Vec<(Player, Added)>,
    /// The same for the turn before.
    pub(super) of_last_turn: Vec<(Player, Added)>,
    /// The cause of each act of the step's log, in its order: the card whose question named the card
    /// moved, or whose trigger, Boon or Hex moved it. `None`: an instruction of the card in play.
    pub(super) causes: Vec<Option<CardId>>,
    /// The Hexes still being followed when each act of the log came, a bit each: a card Locusts gains
    /// can bring the next Hex.
    pub(super) under: Vec<u16>,
    /// The cards gained and trashed whose windows can still be open, each with the Hexes followed.
    windows: Vec<(CardId, u16)>,
    /// The places in the step's log of the entries taken out of it.
    pub(super) taken: Vec<usize>,
    /// The cards gained in the step, each with its cause.
    gains: Vec<(CardId, Option<CardId>)>,
    /// What the cards trashed added to each player's hand, and the cards they gained: left in the
    /// log.
    pub(super) by_trashed: [i64; Player::COUNT],
    pub(super) gained_by_trashed: Vec<(Player, CardId)>,
    open: Vec<Open>,
    /// The first gain of the step by another player than its effect's.
    wrong: Option<String>,
    /// The answers of the step that name a card, the run loop's own too, less those whose move has
    /// come.
    picks: Vec<Pick>,
    /// What a Boon had still to do when Cave Dwellers was taken up.
    unended: Option<String>,
    /// The River's Gifts of the turn in progress when the step ended the one before.
    next_rivers: Option<[u16; Player::COUNT]>,
    /// Conclave's Actions to come: where each waits on the stack.
    conclaves: Vec<usize>,
    /// How many of them waited on the stack before the step, and wait on it after it.
    pub(super) waiting: (u8, u8),
    /// Conclave's Actions that came in the step.
    pub(super) landed: u8,
    /// The Buys of Forum that came in the step to the turn's player, in a turn that went on.
    pub(super) landed_buys: u8,
    /// Whether a Forum's gain window of the other player acted in such a step.
    pub(super) forum_elsewhere: bool,
    /// The Forum Buys of the turn in progress, and of the turn before.
    pub(super) forum_of_turn: u8,
    pub(super) forum_of_last_turn: u8,
}

impl Beside {
    /// A choice, made in `s`.
    pub(super) fn see(&mut self, s: &State, d: Decision, c: Choice) {
        if c.is_token_move(d.kind) {
            return;
        }
        // A set is moved together once its last card is picked: the picks before this one belong to it while
        // the same card asks on.
        self.picks.retain(|k| Asker::Card(k.by) == d.kind.asker);
        let at = Asked::of(s);
        self.picked(d, c, at.number);
        self.cut_first = d.kind.asker == Asker::Card(id::FRIGATE);
        // The answer moves the card the window is about, from where it was gained to.
        let about = |by, verb| {
            let card = super::moved::about(s);
            let hand = -i64::from(super::gained_to_hand(s));
            card.map(|_| (by, vec![Moves { card, ..moves(verb, 1, hand, 0) }]))
        };
        let started = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 1, Choice::Card(id::MARKET_SQUARE)) => Some((id::MARKET_SQUARE, MARKET_SQUARE.to_vec())),
            (Asker::Turn(_), 1, Choice::Card(by @ (id::MONKEY | id::ROAD_NETWORK)))
                if at.window == Some(When::Gain) =>
            {
                // The -1 Card token takes the one card.
                let there = s.size(Loc::Deck(d.subject)) + s.size(Loc::Discard(d.subject)) > 0;
                let one = Moves { required: there, ..draw(1) };
                Some((by, if s.has_minus_card(d.subject) { Vec::new() } else { vec![one] }))
            }
            (Asker::Turn(_), 1, Choice::Card(id::TUNNEL)) => Some((id::TUNNEL, TUNNEL.to_vec())),
            (Asker::Card(id::WATCHTOWER), 0, Choice::Mode(0)) => about(id::WATCHTOWER, Verb::Trash),
            (Asker::Card(id::WATCHTOWER), 0, Choice::Mode(_)) => about(id::WATCHTOWER, Verb::TakeMoved),
            (Asker::Card(by), _, Choice::Mode(1)) if PUTTERS.contains(&by) => about(by, Verb::TakeMoved),
            // Taken up, it is paid: that is its answer.
            (Asker::Turn(_), 1, Choice::Card(id::TRAPPERS_LODGE)) => about(id::TRAPPERS_LODGE, Verb::TakeMoved),
            _ => None,
        };
        if let Some((by, to_come)) = started {
            let taken = !moves_on(by);
            let under = self.windows.last().map_or(0, |w| w.1);
            self.open.push(Open { by, player: d.subject, to_come, place: None, taken, of_trash: false, under });
        }
        // The Duchy or the Estates, as far as the pile has them.
        if let (Asker::Card(by @ (id::HUNTING_GROUNDS | id::SPRAWLING_CASTLE)), Choice::Mode(m)) = (d.kind.asker, c) {
            let lands = if m == 0 { gain(id::DUCHY) } else { Moves { most: 3, ..gain(id::ESTATE) } };
            let asks =
                |o: &&mut Open| o.by == by && o.player == d.subject && o.to_come.iter().any(|x| x.card.is_none());
            if let Some(o) = self.open.iter_mut().rev().find(asks) {
                o.to_come = vec![lands];
            }
        }
        if let (Asker::Card(by), Choice::Stop) = (d.kind.asker, c) {
            self.open.retain(|o| o.by != by);
        }
        // Cave Dwellers is taken up in the window the turn starts with, where a Boon received before
        // has ended: the card discarded and the one drawn are the Ally's.
        if let (Asker::Turn(_), 1, Choice::Card(id::CAVE_DWELLERS)) = (d.kind.asker, d.kind.step, c) {
            self.unended = self.close((s, s), false).err();
        }
        if let (Asker::Card(id::CONCLAVE), 0, Choice::Card(_)) = (d.kind.asker, d.kind.step, c) {
            self.conclaves.push(s.stack.as_slice().len() - 1);
        }
    }

    /// An answer of the step that the run loop gave itself.
    pub(super) fn answered(&mut self, at: &Asked, d: Decision, c: Choice) {
        self.picked(d, c, at.number);
        let by = super::taken_at_a_gain(at, d, c).filter(|by| [id::MONKEY, id::ROAD_NETWORK].contains(by));
        self.drawing.extend(by.map(|by| (at.number, d.subject, by)));
    }

    /// The places in the log of the discards that Frigates made: the last of their player's, as the cut
    /// comes once the play has resolved, or the first when the step's own choice ended the picks. `asks`: whom one asks for the next pick,
    /// so that those since are not moved yet.
    fn cuts(&mut self, log: &[Entry], asks: Option<Player>) -> Vec<usize> {
        self.cut = [0; Player::COUNT];
        let mut cuts = Vec::new();
        for p in [Player::P0, Player::P1] {
            let left = &mut self.cutting[p.index()];
            let its = |n: u16, e: &Entry| matches!(*e, Entry::Moved { player, verb: Verb::DiscardTogether, count, .. } if player == p && count <= n);
            let first = self.cut_first.then(|| log.iter().position(|e| its(*left, e))).flatten();
            let last = (0..log.len()).rev().filter(|&i| Some(i) != first && asks != Some(p));
            for i in first.into_iter().chain(last) {
                if let Entry::Moved { count, .. } = log[i] {
                    if *left > 0 && its(*left, &log[i]) {
                        *left -= count;
                        self.cut[p.index()] += count;
                        cuts.push(i);
                    }
                }
            }
        }
        cuts
    }

    /// A choice of the step, the run loop's own too, made in turn `turn`.
    fn picked(&mut self, d: Decision, c: Choice, turn: u16) {
        if let (Asker::Card(id::FRIGATE), Choice::Card(_)) = (d.kind.asker, c) {
            self.cutting[d.subject.index()] += 1;
        }
        if let (Asker::Card(by), Choice::Card(card)) = (d.kind.asker, c) {
            let trash = super::TRASHING.contains(&(by, d.kind.step));
            self.picks.push(Pick { by, card, trash, turn });
        }
    }

    /// The log of the step without what a Monkey or a Road Network drew at a gain in it.
    pub(super) fn but_draws_at_gains<'a>(&self, log: &'a [Entry]) -> Cow<'a, [Entry]> {
        let drawn = |i: usize| drawn_at_a_gain(log, &self.causes, i);
        if !(0..log.len()).any(drawn) {
            return Cow::Borrowed(log);
        }
        log.iter().enumerate().filter(|&(i, _)| !drawn(i)).map(|(_, e)| e.clone()).collect()
    }

    /// The copies of `card` gained in the step by a cause that is none of `own`: beside what the card
    /// in play, or one of `own`, gained.
    pub(super) fn gained_beside(&self, card: CardId, own: &[CardId]) -> u8 {
        let beside = |g: &&(CardId, Option<CardId>)| g.0 == card && g.1.is_some_and(|by| !own.contains(&by));
        self.gains.iter().filter(beside).count() as u8
    }

    /// Reads the step from `before` to `s`, of whose acts `log` the last `of_latest` belong to the
    /// turn in progress in `s`. The log without the moves read here, when there was one, and how many
    /// of its entries came before that turn began; or what is wrong.
    pub(super) fn read(
        &mut self,
        before: &State,
        s: &State,
        log: &[Entry],
        of_latest: usize,
    ) -> Result<Option<(Vec<Entry>, usize)>, String> {
        if let Some(wrong) = self.unended.take() {
            return Err(wrong);
        }
        (self.added, self.trashed) = Default::default();
        self.by_trashed = Default::default();
        self.gained.clear();
        self.gained_by_trashed.clear();
        self.gains.clear();
        self.causes = vec![None; log.len()];
        self.under = vec![0; log.len()];
        if let Some(rivers) = self.next_rivers.take() {
            self.rivers = rivers;
        }
        let ended = s.turn.number != before.turn.number;
        let begins = if ended { log.len() - of_latest } else { log.len() };
        let asks = s.decision().filter(|d| d.kind.asker == Asker::Card(id::FRIGATE)).map(|d| d.subject);
        let cuts = self.cuts(log, asks);
        // The -1 Card token takes the one card of a player's first draw.
        for p in [Player::P0, Player::P1].into_iter().filter(|&p| before.has_minus_card(p)) {
            if let Some(i) = self.drawing.iter().position(|d| d.1 == p) {
                self.drawing.remove(i);
            }
        }
        let mut taken = Vec::new();
        for (i, e) in log.iter().enumerate() {
            if i == begins {
                self.begin_turn();
            }
            match e {
                Entry::Received { player, fate } => {
                    self.picks.retain(|p| p.card != *fate);
                    // A Boon comes while nothing else resolves; a Hex can come of a card another gained.
                    if info(*fate).types.has(Types::BOON) {
                        self.close((before, s), false)?;
                    }
                    // The -1 Card token takes a card of the gift's draw.
                    let lost = 1 - super::cards_due(before, *player, &log[..i], 1);
                    self.received(*player, *fate, lost);
                    self.causes[i] = Some(*fate);
                }
                // Procession trashes a card when its plays are over, all they set off included.
                Entry::Played { .. }
                | Entry::Bought { .. }
                | Entry::Moved { verb: Verb::Cleanup | Verb::TrashThis, .. } => {
                    if let Entry::Played { card, .. } = e {
                        self.picks.retain(|p| p.trash || p.card != *card);
                    }
                    self.close((before, s), false)?;
                }
                Entry::Moved { player, count, .. } if cuts.contains(&i) => {
                    self.causes[i] = Some(id::FRIGATE);
                    let n = i64::from(*count);
                    self.add(*player, None, Added { hand: -n, left: n, ..Added::default() });
                    taken.push(i);
                }
                Entry::Moved { player, verb, count, cards, .. } => {
                    let token = |p| 1 - super::cards_due(before, p, &log[..i], 1);
                    let turn = if i < begins { before.turn.number } else { s.turn.number };
                    let last = log[..i].last().and_then(|e| match e {
                        Entry::Moved { player: p, verb, cards, .. } if p == player => Some((*verb, &cards[..])),
                        _ => None,
                    });
                    // War trashes the card it has just turned up, or none.
                    let turns_up = matches!(verb, Verb::RevealTop | Verb::Shuffle);
                    if !turns_up && last != Some((Verb::RevealTop, &cards[..])) {
                        self.open.iter_mut().filter(|o| o.by == id::WAR).for_each(|o| o.to_come.clear());
                    }
                    let (cause, takes, under) = self.takes(before, (*player, turn), *verb, *count, cards, token);
                    (self.causes[i], self.under[i]) = (cause, under);
                    let own_turn = [before.turn.player, before.turn.controller] == [*player; 2];
                    let castle = last == Some((Verb::Gain, &[id::HAUNTED_CASTLE])) && i < begins && !own_turn;
                    if castle && cause.is_none() && (*verb, &cards[..]) == (Verb::Gain, &[id::GOLD]) {
                        return Err(format!(
                            "{player:?} gained a Gold for a Haunted Castle on the other player's turn"
                        ));
                    }
                    if takes {
                        taken.push(i);
                    }
                }
                _ => {}
            }
        }
        if ended && begins == log.len() {
            self.begin_turn();
        }
        self.drawing.clear();
        if let Some(wrong) = self.wrong.take() {
            return Err(wrong);
        }
        let asks = s.decision().map(|d| (d.kind.asker, d.kind.step));
        if ended || matches!(asks, None | Some((Asker::Turn(_), 0))) {
            self.close((before, s), !ended && s.result.is_none())?;
        }
        // The Action comes once the card picked has resolved.
        let action = Frame::Engine(EngineFrame::Step(Step::Counter(Counter::Actions(1))));
        let waited = self.conclaves.len();
        let had = self.conclaves.iter().filter(|&&at| before.stack.as_slice().get(at) == Some(&action)).count();
        self.conclaves.retain(|&at| s.stack.as_slice().get(at) == Some(&action));
        self.waiting = (had as u8, self.conclaves.len() as u8);
        self.landed = (waited - self.conclaves.len()) as u8;
        self.added[before.turn.player.index()].actions += i64::from(self.landed);
        self.forum(before, s, log, begins);
        let mut at = 0..;
        let mut rest = || log.iter().filter(|_| !taken.contains(&at.next().expect("endless"))).cloned().collect();
        let own = begins - taken.iter().filter(|&&i| i < begins).count();
        let rest = (!taken.is_empty()).then(|| (rest(), own));
        self.taken = taken;
        Ok(rest)
    }

    fn begin_turn(&mut self) {
        self.next_rivers = Some([0; Player::COUNT]);
        self.of_last_turn = std::mem::take(&mut self.of_turn);
        self.forum_of_last_turn = std::mem::take(&mut self.forum_of_turn);
        self.open.clear();
        self.windows.clear();
    }

    /// Forum gives its gainer a Buy when the gain's window reaches it, which may be a step after
    /// the gain, and only the gainer who has the turn can use one (`docs/rules/cards/empires.md`,
    /// Forum): the windows that acted are the gains the log shows, less those still waiting.
    fn forum(&mut self, before: &State, s: &State, log: &[Entry], begins: usize) {
        (self.landed_buys, self.forum_elsewhere) = (0, false);
        if s.slot_of(id::FORUM).is_none() {
            return;
        }
        let (had, waits) = (forum_waits(before), forum_waits(s));
        let turn = before.turn.player;
        if s.turn.number == before.turn.number {
            let acted = |p: Player| had[p.index()] + forum_gains(log, p) - waits[p.index()];
            self.landed_buys = acted(turn);
            self.forum_elsewhere = acted(turn.other()) > 0;
            self.forum_of_turn += self.landed_buys;
            self.added[turn.index()].buys += i64::from(self.landed_buys);
        } else {
            // No window waits across the end of a turn.
            let next = s.turn.player;
            self.forum_of_last_turn += had[turn.index()] + forum_gains(&log[..begins], turn);
            self.forum_of_turn += forum_gains(&log[begins..], next) - waits[next.index()];
        }
    }

    fn received(&mut self, player: Player, fate: CardId, lost: u16) {
        let mut now = Added::default();
        match fate {
            id::THE_FIELDS_GIFT => (now.actions, now.coins) = (1, 1),
            id::THE_FORESTS_GIFT => (now.buys, now.coins) = (1, 1),
            id::THE_RIVERS_GIFT => {
                self.next_rivers.as_mut().unwrap_or(&mut self.rivers)[player.index()] += 1;
            }
            _ => {}
        }
        self.of_turn.push((player, Added::default()));
        let place = Some(self.of_turn.len() - 1);
        now.token = lost > 0 && MOVES.iter().any(|m| m.0 == fate && m.1.iter().any(|x| x.verb == Verb::Draw));
        self.add(player, place, now);
        if let Some(&(by, to_come)) = MOVES.iter().find(|m| m.0 == fate) {
            let mut to_come = to_come.to_vec();
            to_come.iter_mut().filter(|m| m.verb == Verb::Draw).for_each(|m| m.most -= lost.min(m.most));
            to_come.retain(|m| m.most > 0);
            // The Hex a Cursed Village brings comes while those it was gained under are followed.
            let village = self.windows.iter().rposition(|w| w.0 == id::CURSED_VILLAGE);
            let under = village.filter(|_| info(fate).types.has(Types::HEX)).map_or(0, |i| self.windows.remove(i).1);
            self.open.push(Open { by, player, to_come, place, taken: true, of_trash: false, under });
        }
    }

    fn add(&mut self, player: Player, place: Option<usize>, more: Added) {
        let to = |a: &mut Added| {
            a.actions += more.actions;
            a.buys += more.buys;
            a.coins += more.coins;
            a.hand += more.hand;
            a.left += more.left;
            a.token |= more.token;
            a.nomads += more.nomads;
        };
        to(&mut self.added[player.index()]);
        if let Some(i) = place {
            to(&mut self.of_turn[i].1);
        }
    }

    /// The cause of the move, whether it is taken out of the log, and the Hexes it came under: the card that asked for the card
    /// moved, or else the latest that is open and makes such a move by itself. `token`: 1 when the
    /// -1 Card token takes the next card a player would draw.
    fn takes(
        &mut self,
        before: &State,
        (player, turn): (Player, u16),
        verb: Verb,
        count: u16,
        cards: &[CardId],
        token: impl Fn(Player) -> u16,
    ) -> (Option<CardId>, bool, u16) {
        // What a possessed player would gain goes to the possessor.
        let owner = |o: &Open| {
            let possessed = verb == Verb::Gain && o.player == before.turn.player;
            if possessed {
                before.turn.controller
            } else {
                o.player
            }
        };
        let fits =
            |m: &Moves| m.verb == verb && count <= m.most && m.card.is_none_or(|c| cards.iter().all(|&x| x == c));
        let trashes = matches!(verb, Verb::Trash | Verb::TrashFromDeck | Verb::TrashTogether | Verb::TrashThis);
        // The latest effect makes a move no question names before anything a later question does.
        let at_once = |o: &Open| {
            let next = |m: &&Moves| fits(m) && (m.card.is_some() || unasked(o.by, verb, cards));
            owner(o) == player && o.to_come.first().filter(next).is_some()
        };
        let asked = (verb == Verb::Gain || trashes) && !self.open.last().is_some_and(at_once);
        // A Boon or a Hex asks once it is received.
        let received = |by| !MOVES.iter().any(|m| m.0 == by) || self.open.iter().any(|o| o.by == by);
        let its = |p: &Pick| cards.contains(&p.card) && p.trash == trashes && p.turn <= turn && received(p.by);
        let named = asked.then(|| self.picks.iter().position(its)).flatten();
        let pick = named.map(|i| self.picks.remove(i).by);
        // A question the run loop answered itself: the gain may lie a step back, and the draw is all there
        // is to see (`LastingRecord` counts those due).
        let its = |d: &(u16, Player, CardId)| (d.0, d.1) == (turn, player);
        if let Some(i) = self.drawing.iter().position(its).filter(|_| verb == Verb::Draw && count == 1) {
            let by = self.drawing.remove(i).2;
            let to_come = vec![Moves { required: false, ..draw(1) }];
            self.open.push(Open { by, player, to_come, place: None, taken: true, of_trash: false, under: 0 });
        }
        let found = self.open.iter().enumerate().rev().find_map(|(i, o)| {
            let its = |m: &Moves| fits(m) && (pick.is_some() || m.card.is_some() || unasked(o.by, verb, cards));
            let at = o.to_come.iter().position(its).filter(|_| owner(o) == player)?;
            pick.is_none_or(|by| by == o.by).then_some((i, at))
        });
        let waits = |o: &Open| pick == Some(o.by) && o.to_come.iter().any(fits);
        if verb == Verb::Gain && found.is_none() && self.open.iter().any(waits) && self.wrong.is_none() {
            self.wrong = Some(format!("{player:?} gained {cards:?}, the pick of the other player's {pick:?}"));
        }
        let shown = verb == Verb::Reveal && cards == [id::WATCHTOWER];
        let by = found.map(|(i, _)| self.open[i].by).or(pick).or(shown.then_some(id::WATCHTOWER));
        let (taken, mut of_trash) = found.map_or((false, false), |(i, _)| (self.open[i].taken, self.open[i].of_trash));
        let under = match (found, by) {
            (Some((i, _)), _) => self.open[i].under | hex_bit(self.open[i].by),
            // Sewers answers the trash before it; any other card acts in the windows of its own gain or
            // trash.
            (None, Some(id::SEWERS)) => self.windows.last().map_or(0, |w| w.1),
            (None, Some(by)) => self.windows.iter().rfind(|w| w.0 == by).map_or(0, |w| w.1),
            (None, None) => 0,
        };
        if verb == Verb::Gain || trashes {
            self.windows.extend(cards.iter().map(|&c| (c, under)));
        }
        let to_hand = cards.iter().filter(|c| super::GAINED_TO_HAND.contains(c)).count() as i64;
        let place = found.and_then(|(i, at)| {
            let o = &mut self.open[i];
            o.to_come.drain(..at);
            let m = o.to_come[0];
            // Two cards are drawn, and three Estates gained, one by one; any other move is one act.
            if matches!(verb, Verb::Draw | Verb::Gain) && count < m.most {
                o.to_come[0].most -= count;
            } else {
                o.to_come.remove(0);
            }
            // For a Copper or an Estate Locusts gives a Curse, and asks for no card.
            if trashes && o.by == id::LOCUSTS && [[id::COPPER], [id::ESTATE]].iter().any(|c| cards == c) {
                o.to_come.iter_mut().for_each(|m| m.card = Some(id::CURSE));
            }
            let (by, n) = (o.by, i64::from(count));
            // Plague's Curse goes to the hand whatever it is.
            let own = if verb == Verb::Gain && m.hand == 0 { to_hand } else { 0 };
            // What the possessor gains is no card of the receiver's.
            let place = o.place.filter(|_| o.player == player);
            if !taken {
                self.by_trashed[player.index()] += if of_trash || moves_on(by) { n * m.hand } else { 0 };
                return place;
            }
            let nomads = matches!(verb, Verb::Gain | Verb::Trash | Verb::TrashFromDeck)
                && cards.contains(&id::NOMADS)
                && player == before.turn.player
                && by != id::THE_FLAMES_GIFT;
            let nomads = 2 * i64::from(nomads);
            self.add(
                player,
                place,
                Added { hand: n * m.hand + own, left: n * m.left - own, nomads, ..Added::default() },
            );
            if verb == Verb::Gain {
                self.gained.extend_from_slice(cards);
            } else if matches!(by, id::LOCUSTS | id::WAR) {
                self.trashed[player.index()] += u64::from(count);
            }
            place
        });
        if verb == Verb::Gain {
            self.gains.extend(cards.iter().map(|&c| (c, by)));
            if of_trash && !taken {
                self.gained_by_trashed.extend(cards.iter().map(|&c| (player, c)));
                self.by_trashed[player.index()] += to_hand;
            }
        }
        of_trash |= trashes;
        let gains = &self.gains;
        let in_pile = |c: CardId| {
            let gained = gains.iter().filter(|g| g.0 == c).count();
            before.slot_of(c).is_some_and(|k| usize::from(before.count(Loc::Supply, k)) > gained)
        };
        let mut opens = |by, player: Player, mut m: Moves, place, taken| {
            let lost = if m.verb == Verb::Draw { token(player) } else { 0 };
            // A card that goes back to its pile as the turn ends was not there to be gained.
            m.required &= m.card.is_none_or(in_pile);
            let to_come = if m.most > lost { vec![Moves { most: m.most - lost, ..m }] } else { Vec::new() };
            self.open.push(Open { by, player, to_come, place, taken, of_trash, under });
        };
        for &c in cards {
            if let Some(&(_, m)) = TRASHED.iter().find(|t| trashes && t.0 == c) {
                // The start-of-turn record reads the others from the choices.
                let place = place.filter(|_| super::draws_when_trashed(c) > 0 && by != Some(id::THE_FLAMES_GIFT));
                opens(c, player, m, place, taken);
            }
            if verb != Verb::Gain {
                continue;
            }
            match c {
                id::SKULK => opens(c, player, gain(id::GOLD), place, true),
                id::CRUMBLING_CASTLE => opens(c, player, gain(id::SILVER), place, taken),
                // Not at a gain of the possessor's (`docs/rules/cards/empires.md`).
                id::HAUNTED_CASTLE if [before.turn.player, before.turn.controller] == [player; 2] => {
                    opens(c, player, gain(id::GOLD), place, taken);
                }
                id::PORT | id::EXPERIMENT if by != Some(c) => opens(c, player, gain(c), place, taken),
                id::SPRAWLING_CASTLE => opens(c, player, moves(Verb::Gain, 3, 0, 1), place, taken),
                id::LOST_CITY => opens(c, player.other(), Moves { required: false, ..draw(1) }, None, false),
                _ => {}
            }
        }
        (by, taken, under)
    }

    /// Nothing open can move any more. `quiet`: nothing has moved since but what the log shows, so
    /// a player with cards to draw had them.
    fn close(&mut self, (before, s): (&State, &State), quiet: bool) -> Result<(), String> {
        self.windows.clear();
        for o in std::mem::take(&mut self.open) {
            let missing = o.to_come.iter().find(|m| {
                let there = match m.card {
                    Some(c) => s.slot_of(c).is_some_and(|k| s.count(Loc::Supply, k) > 0),
                    // A gain of the step can bring the first card to draw after the draw found none.
                    None => {
                        let pile = |s: &State| s.size(Loc::Deck(o.player)) + s.size(Loc::Discard(o.player));
                        quiet && pile(before) > 0 && pile(s) > 0
                    }
                };
                m.required && there
            });
            if let Some(m) = missing {
                return Err(format!("{} made no {:?} for {:?}", o.by.name(), m.verb, o.player));
            }
        }
        Ok(())
    }
}

/// Whether entry `j` of the log is the draw of a Monkey or a Road Network at the other player's gain, or the
/// shuffle for it, which comes right before it. `causes`: `Beside::causes`.
pub(super) fn drawn_at_a_gain(log: &[Entry], causes: &[Option<CardId>], j: usize) -> bool {
    let its = |j: usize| matches!(causes.get(j), Some(Some(id::MONKEY | id::ROAD_NETWORK)));
    its(j) || matches!(log[j], Entry::Moved { verb: Verb::Shuffle, .. }) && its(j + 1)
}

/// The Forums among the cards `p` gained.
fn forum_gains(log: &[Entry], p: Player) -> u8 {
    let gained = |e: &Entry| match e {
        Entry::Moved { player, verb: Verb::Gain, cards, .. } if *player == p => {
            cards.iter().filter(|&&c| c == id::FORUM).count() as u8
        }
        _ => 0,
    };
    log.iter().map(gained).sum()
}

/// The gain windows on the stack of `s` in which a Forum's own Buy has still to come, by gainer.
fn forum_waits(s: &State) -> [u8; Player::COUNT] {
    let mut waits = [0; Player::COUNT];
    for f in s.stack.as_slice() {
        match *f {
            Frame::Engine(EngineFrame::Window(Window { when: When::Gain, player, about: About::Moved(m), .. }))
                if m.own && s.id(m.card) == id::FORUM =>
            {
                waits[player.index()] += 1;
            }
            Frame::Engine(EngineFrame::WindowEach { when: When::Gain, player, card, n, .. })
                if s.id(card) == id::FORUM =>
            {
                waits[player.index()] += n;
            }
            _ => {}
        }
    }
    waits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Impl;
    use crate::turn::When;

    /// A card with a trigger at a trash is in `TRASHED`, or listed here as one `Beside` need not
    /// read.
    #[test]
    fn every_trigger_at_a_trash_is_read_or_known() {
        // Market Square is read at the window it is chosen in (`see`); Tomb, Flag Bearer and Nomads
        // move no card, and Nomads' coins are `villages::gave`'s; Sewers trashes at a choice of its own;
        // Silk Merchant moves no card, and `TokenRecord` reads its tokens.
        let known = [id::MARKET_SQUARE, id::TOMB, id::NOMADS, id::FLAG_BEARER, id::SEWERS, id::SILK_MERCHANT];
        for c in (0..crate::CARD_COUNT as u16).map(CardId) {
            let at_a_trash = |card: Impl| (0..).map_while(|i| card.trigger(i)).any(|t| t.when == When::Trash);
            if Impl::of(c).is_some_and(at_a_trash) {
                assert!(TRASHED.iter().any(|t| t.0 == c) != known.contains(&c), "{}", c.name());
            }
        }
    }
}
