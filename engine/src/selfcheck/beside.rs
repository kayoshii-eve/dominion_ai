//! What comes in a step beside the card another record counts: the moves and counters of the Boons
//! and Hexes received, the trash of a gained Crumbling Castle by a Watchtower, what a card either trashes does,
//! the Gold a Market Square, a Tunnel or a gained Skulk brings, and Conclave's Action. Each of them
//! can come in a window that opens between two gains of another card, so they are read here once,
//! whatever opened the window, and no record allows for one of them by itself. The records that
//! count a hand, the counters of the turn, trashes or gains take it from here, each step once, and
//! read the public log without these moves (`docs/rules/cards/nocturne.md`).
//! Forum's Buy, which its own gain brings beside whatever gained it, is counted here too.

use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Player, Types};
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

/// The moves of an effect that a choice in a window starts: a Watchtower's trash of a Crumbling
/// Castle, and the Reactions that bring a Gold. The Castle's Silver can come steps later, and the
/// record of Horses would no longer owe it. A Watchtower's other trashes stay in the log: what the
/// trashed card gains is its own to the other records, and another card's gain can come first.
const WATCHTOWER: &[Moves] = &[moves(Verb::Trash, 1, 0, 0)];
const MARKET_SQUARE: &[Moves] =
    &[Moves { card: Some(id::MARKET_SQUARE), ..moves(Verb::Discard, 1, -1, 1) }, gain(id::GOLD)];
const TUNNEL: &[Moves] = &[Moves { card: Some(id::TUNNEL), ..moves(Verb::RevealDiscarded, 1, 0, 0) }, gain(id::GOLD)];

/// The moves a card makes when a Boon, a Hex or a Watchtower trashes it (`docs/rules/cards/dark_ages.md`).
const TRASHED: [(CardId, Moves); 5] = [
    (id::CRUMBLING_CASTLE, gain(id::SILVER)),
    (id::RATS, Moves { required: false, ..draw(1) }),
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
}

#[derive(Clone, Debug, Default)]
pub(super) struct Beside {
    /// What came in the step in progress, by player; the cards gained; and the cards Locusts and
    /// War trashed.
    pub(super) added: [Added; Player::COUNT],
    pub(super) gained: Vec<CardId>,
    pub(super) trashed: [u64; Player::COUNT],
    /// The River's Gifts received in the turn the step began in.
    pub(super) rivers: [u16; Player::COUNT],
    /// What each Boon and Hex of the turn in progress has added so far, in the order received.
    pub(super) of_turn: Vec<(Player, Added)>,
    /// The same for the turn before.
    pub(super) of_last_turn: Vec<(Player, Added)>,
    open: Vec<Open>,
    /// How many of them were open when the choice of the step was made.
    older: usize,
    /// What a Boon had still to do when Cave Dwellers was taken up.
    unended: Option<String>,
    /// The River's Gifts of the turn in progress when the step ended the one before.
    next_rivers: Option<[u16; Player::COUNT]>,
    /// The card that asked for the choice of the step.
    asked: Option<CardId>,
    /// Sewers trashed a Crumbling Castle in the step: the next Silver gained is the Castle's.
    sewers_castle: bool,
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
        // A Watchtower's answer gains nothing: the gains of the step are what waited under its window.
        self.asked = match d.kind.asker {
            Asker::Card(by) if by != id::WATCHTOWER => Some(by),
            _ => None,
        };
        let started = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 1, Choice::Card(id::MARKET_SQUARE)) => Some((id::MARKET_SQUARE, MARKET_SQUARE)),
            (Asker::Turn(_), 1, Choice::Card(id::TUNNEL)) => Some((id::TUNNEL, TUNNEL)),
            (Asker::Card(id::WATCHTOWER), 0, Choice::Mode(0))
                if super::moved::about(s) == Some(id::CRUMBLING_CASTLE) =>
            {
                Some((id::WATCHTOWER, WATCHTOWER))
            }
            _ => None,
        };
        if let Some((by, to_come)) = started {
            self.open.push(Open { by, player: d.subject, to_come: to_come.to_vec(), place: None });
        }
        if let (Asker::Card(by), Choice::Stop) = (d.kind.asker, c) {
            self.open.retain(|o| o.by != by);
        }
        // Cave Dwellers is taken up in the window the turn starts with, where a Boon received before
        // has ended: the card discarded and the one drawn are the Ally's.
        if let (Asker::Turn(_), 1, Choice::Card(id::CAVE_DWELLERS)) = (d.kind.asker, d.kind.step, c) {
            self.unended = self.close(s, false).err();
        }
        self.older = self.open.len();
        if let (Asker::Card(id::CONCLAVE), 0, Choice::Card(_)) = (d.kind.asker, d.kind.step, c) {
            self.conclaves.push(s.stack.as_slice().len() - 1);
        }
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
        self.sewers_castle = false;
        self.gained.clear();
        if let Some(rivers) = self.next_rivers.take() {
            self.rivers = rivers;
        }
        let ended = s.turn.number != before.turn.number;
        let begins = if ended { log.len() - of_latest } else { log.len() };
        let mut taken = Vec::new();
        for (i, e) in log.iter().enumerate() {
            if i == begins {
                self.begin_turn();
            }
            match e {
                Entry::Received { player, fate } => {
                    // A Boon comes while nothing else resolves; a Hex can come of a card another gained.
                    if info(*fate).types.has(Types::BOON) {
                        self.close(s, false)?;
                    }
                    // The -1 Card token takes a card of the gift's draw.
                    let lost = 1 - super::cards_due(before, *player, &log[..i], 1);
                    self.received(*player, *fate, lost);
                }
                Entry::Played { .. } | Entry::Bought { .. } | Entry::Moved { verb: Verb::Cleanup, .. } => {
                    self.close(s, false)?;
                }
                Entry::Moved { player, verb, count, cards, .. } => {
                    let sewers = self.asked == Some(id::SEWERS) && *verb == Verb::Trash;
                    self.sewers_castle |= sewers && cards.contains(&id::CRUMBLING_CASTLE);
                    if self.takes(before, *player, *verb, *count, cards) {
                        taken.push(i);
                    }
                }
                _ => {}
            }
        }
        if ended && begins == log.len() {
            self.begin_turn();
        }
        let asks = s.decision().map(|d| (d.kind.asker, d.kind.step));
        if ended || matches!(asks, None | Some((Asker::Turn(_), 0))) {
            self.close(s, !ended && s.result.is_none())?;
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
        Ok((!taken.is_empty()).then(|| (rest(), own)))
    }

    fn begin_turn(&mut self) {
        self.next_rivers = Some([0; Player::COUNT]);
        self.of_last_turn = std::mem::take(&mut self.of_turn);
        self.forum_of_last_turn = std::mem::take(&mut self.forum_of_turn);
        self.open.clear();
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
            self.open.push(Open { by, player, to_come, place });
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

    /// Whether the move belongs to what is open, the latest first.
    fn takes(&mut self, before: &State, player: Player, verb: Verb, count: u16, cards: &[CardId]) -> bool {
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
        if verb == Verb::Gain && cards == [id::SILVER] && std::mem::take(&mut self.sewers_castle) {
            return false;
        }
        let (asked, older) = (self.asked, self.older);
        let found = self.open.iter().enumerate().rev().find_map(|(i, o)| {
            // What a Hex of an earlier step left open takes no gain of another card's choice, that
            // of a card named by the Hex alone apart. Sewers gains nothing: a gain in the step of its
            // choice is what it cut off.
            let cuts = |by: CardId| by != o.by && by != id::SEWERS;
            let theirs = verb == Verb::Gain && i < older && asked.is_some_and(cuts);
            let its = |m: &Moves| fits(m) && (m.card.is_some() || !theirs);
            let at = o.to_come.iter().position(its).filter(|_| owner(o) == player)?;
            Some((i, at))
        });
        let by = found.map(|(i, _)| self.open[i].by);
        let second_port = by == Some(id::PORT);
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
            let (by, n) = (o.by, i64::from(count));
            // What the possessor gains is no card of the receiver's.
            let place = o.place.filter(|_| o.player == player);
            let nomads = matches!(verb, Verb::Gain | Verb::Trash | Verb::TrashFromDeck)
                && cards.contains(&id::NOMADS)
                && player == before.turn.player
                && by != id::THE_FLAMES_GIFT;
            let nomads = 2 * i64::from(nomads);
            self.add(player, place, Added { hand: n * m.hand, left: n * m.left, nomads, ..Added::default() });
            if verb == Verb::Gain {
                self.gained.extend_from_slice(cards);
            } else if matches!(by, id::LOCUSTS | id::WAR) {
                self.trashed[player.index()] += u64::from(count);
            }
            place
        });
        if let (Some(by), Verb::Trash | Verb::TrashFromDeck) = (by, verb) {
            for &(c, m) in TRASHED.iter().filter(|t| cards.contains(&t.0)) {
                // The start-of-turn record reads the others from the choices.
                let place = place.filter(|_| c == id::RATS && by != id::THE_FLAMES_GIFT);
                self.open.push(Open { by: c, player, to_come: vec![m], place });
            }
        }
        if verb == Verb::Gain {
            for &c in cards {
                match c {
                    id::SKULK => self.open.push(Open { by: c, player, to_come: vec![gain(id::GOLD)], place }),
                    // The other records read the Silver of a Castle gained in any other way.
                    id::CRUMBLING_CASTLE if by.is_some() => {
                        self.open.push(Open { by: c, player, to_come: vec![gain(id::SILVER)], place });
                    }
                    // The other records count the second Port of one gained in any other way.
                    id::PORT if by.is_some() && !second_port => {
                        self.open.push(Open { by: c, player, to_come: vec![gain(id::PORT)], place });
                    }
                    _ => {}
                }
            }
        }
        found.is_some()
    }

    /// Nothing open can move any more. `quiet`: nothing has moved since but what the log shows, so
    /// a player with cards to draw had them.
    fn close(&mut self, s: &State, quiet: bool) -> Result<(), String> {
        for o in std::mem::take(&mut self.open) {
            let missing = o.to_come.iter().find(|m| {
                let there = match m.card {
                    Some(c) => s.slot_of(c).is_some_and(|k| s.count(Loc::Supply, k) > 0),
                    None => quiet && s.size(Loc::Deck(o.player)) + s.size(Loc::Discard(o.player)) > 0,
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
        // move no card, and Nomads' coins are `villages::gave`'s; Sewers trashes at a choice of its own.
        let known = [id::MARKET_SQUARE, id::TOMB, id::NOMADS, id::FLAG_BEARER, id::SEWERS];
        for c in (0..crate::CARD_COUNT as u16).map(CardId) {
            let at_a_trash = |card: Impl| (0..).map_while(|i| card.trigger(i)).any(|t| t.when == When::Trash);
            if Impl::of(c).is_some_and(at_a_trash) {
                assert!(TRASHED.iter().any(|t| t.0 == c) != known.contains(&c), "{}", c.name());
            }
        }
    }
}
