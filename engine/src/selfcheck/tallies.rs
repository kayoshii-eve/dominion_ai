//! What the cards that count something owe, worked out apart from the cards
//! (`docs/rules/cards/rising_sun.md`, `renaissance.md`). Aristocrat, Artist and Rice by the
//! cards in play, Rice Broker by the types of the card it trashed, Sea Trade by the Actions in
//! play: each is judged when the choice that sets it off leads straight to the next decision of
//! a turn, or of the same card. Not judged there: a play that stops on another question, a play
//! in a game with a Way, a Throne Room or Rice Broker that another card played, a Reckless
//! Throne Room or Rice Broker, and a Rice Broker that trashes a card with a trigger of its own.
//!
//! Hideout, Scholar and Old Witch are followed through the log of each step (`Followed`), except
//! in a game with a Way and on a Reckless pile. Amass and Gather are held to what they may gain.

use core::cell::Cell;

use super::{cards_due, coins_due, goes_on_around, mate_left, reckless_pile, TRIGGERS};
use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, info, CardId, Player, Types};
use crate::state::{Heir, State};
use crate::turn::Phase;
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

/// The types of a card of kind `c` in the turn of `p`: the printed ones, and for an Estate under
/// `p`'s Inheritance those of an Action and a Command.
fn types(s: &State, p: Player, c: CardId) -> Types {
    let printed = info(c).types;
    if c == id::ESTATE && s.tokens[p.index()].inherited != Heir::NotBought {
        printed.with(Types::ACTION.with(Types::COMMAND))
    } else {
        printed
    }
}

/// The names in play, each with the number of its cards.
fn in_play(s: &State, p: Player) -> Vec<(CardId, u8)> {
    s.kinds.slots().map(|k| (s.id(k), s.count(Loc::InPlay(p), k))).filter(|&(_, n)| n > 0).collect()
}

/// What a step must leave: hand, Actions, Buys and coins of the turn's player.
type Counters = (u16, u8, u8, u16);

fn counters(s: &State, p: Player) -> Counters {
    (s.size(Loc::Hand(p)), s.turn.actions, s.turn.buys, s.turn.coins)
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tallies {
    /// Sea Trade's trash in progress: the Actions it counted and the cards picked.
    trade: Option<(u8, u8)>,
    /// The card whose question this is, when the turn's own Action decision played it: only
    /// then does nothing under it run on once it is answered.
    direct: Option<CardId>,
    /// The play of Hideout, Scholar or Old Witch whose instructions are still running.
    open: Option<Followed>,
    /// The cost of the latest card gained by a Gather in progress.
    gathered: u8,
}

/// One play of Hideout, Scholar or Old Witch, from its `Played` entry to the next play or the
/// next decision of a turn.
#[derive(Clone, Copy, Debug)]
struct Followed {
    card: CardId,
    /// The cards it draws by its text, one less under the -1 Card token.
    due: u16,
    drawn: u16,
    /// Cards were left to draw after the latest one.
    left: bool,
    /// The first entry after the draws ends them: a later one is another effect's.
    drew_all: bool,
    /// Scholar: the cards discarded, and those the hand held where that is known.
    discarded: u16,
    held: Option<u16>,
    /// Hideout: whether its card was trashed, and whether that card was a Victory card.
    trashed: bool,
    victory: bool,
    /// The Curse was gained: Hideout's by its player, Old Witch's by the other.
    cursed: bool,
    /// Old Witch: a Moat was revealed; the victim holds a Curse; the victim was asked.
    moat: bool,
    holds: bool,
    asked: bool,
}

impl Followed {
    /// `curses` is what the Supply holds at the end of the play.
    fn close(self, curses: u8) -> Option<String> {
        let n = self.due;
        let name = self.card.name();
        if self.drawn > n || (self.drawn < n && self.left) {
            return Some(format!("{name} drew {} cards, {n} by its text", self.drawn));
        }
        match self.card {
            id::SCHOLAR if self.held.is_some_and(|h| h != self.discarded) => {
                Some(format!("Scholar discarded {} of {:?} cards held", self.discarded, self.held))
            }
            id::HIDEOUT if !self.trashed && (self.drawn > 0 || self.held.is_some_and(|h| h > 0)) => {
                Some("Hideout trashed nothing".to_string())
            }
            id::HIDEOUT if self.victory && !self.cursed && curses > 0 => {
                Some("Hideout trashed a Victory card and gained no Curse".to_string())
            }
            id::HIDEOUT if self.cursed && !self.victory => {
                Some("Hideout gained a Curse for no Victory card".to_string())
            }
            id::OLD_WITCH if self.cursed == self.moat && (self.cursed || curses > 0) => {
                Some(format!("Old Witch: a Curse gained {}, a Moat revealed {}", self.cursed, self.moat))
            }
            id::OLD_WITCH if self.holds && !self.moat && !self.asked => {
                Some("Old Witch did not ask a player holding a Curse".to_string())
            }
            _ => None,
        }
    }
}

/// The card a judged choice sets off, and how often it follows its instructions for it.
#[derive(Clone, Copy)]
pub(super) struct Judged {
    card: CardId,
    times: u8,
    /// The Action the play itself uses.
    spent: u8,
    /// The card the choice trashed.
    trashed: Option<CardId>,
}

impl Tallies {
    /// Whether the game has a card or an Event of which `follow` or `may_gain` reads the log.
    pub(super) fn reads_moves(s: &State) -> bool {
        [id::HIDEOUT, id::SCHOLAR, id::OLD_WITCH].iter().any(|&c| s.slot_of(c).is_some())
            || [id::AMASS, id::GATHER].iter().any(|&e| super::has_landscape(s, e))
    }

    pub(super) fn judges(&self, s: &State, d: Decision, c: Choice) -> Option<Judged> {
        let Choice::Card(card) = c else { return None };
        let judged = |card, times, spent, trashed| Some(Judged { card, times, spent, trashed });
        let again = |card| 1 + u8::from(reckless_pile(s) == Some(card));
        let way = super::asks_way(s, s.turn.player);
        match (d.kind.asker, d.kind.step) {
            (Asker::Turn(Phase::Action), 0) if !way && [id::ARISTOCRAT, id::ARTIST].contains(&card) => {
                judged(card, again(card), 1, None)
            }
            (Asker::Card(id::THRONE_ROOM), 0)
                if !way && self.direct == Some(id::THRONE_ROOM) && again(id::THRONE_ROOM) == 1 =>
            {
                [id::ARISTOCRAT, id::ARTIST].contains(&card).then_some(())?;
                judged(card, 2 * again(card), 0, None)
            }
            (Asker::Turn(Phase::Treasure), 0) if card == id::RICE => judged(card, again(card), 0, None),
            (Asker::Turn(Phase::Buy), 0) if card == id::SEA_TRADE => judged(card, 1, 0, None),
            // A Reckless Rice Broker may trash a second card within the step, picked without a
            // decision.
            (Asker::Card(id::RICE_BROKER), 0)
                if self.direct == Some(id::RICE_BROKER)
                    && again(id::RICE_BROKER) == 1
                    && !TRIGGERS.iter().any(|&t| t == card.name()) =>
            {
                judged(id::RICE_BROKER, 1, 0, Some(card))
            }
            _ => None,
        }
    }

    /// The first difference after the step from `before` to `s` that the choice `c` of `d` made.
    pub(super) fn differs(
        &mut self,
        judged: Option<Judged>,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        (log, other): (&[Entry], Option<usize>),
        causes: &[Option<CardId>],
    ) -> Option<String> {
        let followed = self.follow(before, s, d, c, (log, other), causes);
        let gained = self.may_gain(before, d, c, log);
        let counted = self.counted(judged, before, s, d, c, log);
        followed.or(gained).or(counted)
    }

    /// Amass and Gather: what was picked may be gained, and it is what was gained.
    fn may_gain(&mut self, before: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
        if d.kind.asker == Asker::Turn(Phase::Buy) && c == Choice::Card(id::GATHER) {
            self.gathered = 0;
        }
        let (Asker::Card(by @ (id::AMASS | id::GATHER)), Choice::Card(card)) = (d.kind.asker, c) else {
            return None;
        };
        let p = before.turn.player;
        let cost = before.slot_of(card).map(|k| before.cost_of(k))?;
        let coins_alone = !cost.potion && cost.debt == 0;
        let may = if by == id::AMASS {
            let in_play = in_play(before, p);
            let no_action = !in_play.iter().any(|&(k, _)| types(before, p, k).has(Types::ACTION));
            no_action && types(before, p, card).has(Types::ACTION) && coins_alone && cost.coins <= 5
        } else {
            let above = std::mem::replace(&mut self.gathered, cost.coins);
            coins_alone && (3..=5).contains(&cost.coins) && cost.coins > above
        };
        let gained = log.iter().find_map(|e| match e {
            Entry::Moved { verb: Verb::Gain, cards, .. } => Some(cards.as_slice()),
            _ => None,
        });
        (!may || gained != Some(&[card][..]))
            .then(|| format!("{} let {card:?} be picked and gained {gained:?}", by.name()))
    }

    /// Hideout, Scholar and Old Witch, from the log of the step and the state before it, so a
    /// step that ends the turn is judged like any other. `other`: the place of a play whose
    /// instructions do not run (`replaced`).
    fn follow(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        (log, other): (&[Entry], Option<usize>),
        causes: &[Option<CardId>],
    ) -> Option<String> {
        if s.has_way() {
            return None;
        }
        let p = before.turn.player;
        let victim = p.other();
        let curse = before.slot_of(id::CURSE);
        let mut curses = curse.map_or(0, |k| before.count(Loc::Supply, k));
        let mut their_curses = curse.map_or(0, |k| before.count(Loc::Hand(victim), k));
        let mut left = before.size(Loc::Deck(p)) + before.size(Loc::Discard(p));
        // The hand held when a card of the choice itself starts, and after the latest Scholar.
        let from_hand = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(Phase::Action) | Asker::Card(id::THRONE_ROOM), 0, Choice::Card(card)) => Some(card),
            _ => None,
        };
        let mut after_scholar = None;
        // Old Witch's answer: at most one card trashed, a Curse, by the player asked.
        let mut answer = (d.kind.asker == Asker::Card(id::OLD_WITCH) && !c.is_token_move(d.kind)).then_some(c);
        let (mut hideouts, mut others) = (0, false);
        // A First Mate around the play draws up to six in the step it leaves.
        let mate = mate_left(before, s);
        for (i, e) in log.iter().enumerate() {
            match e {
                Entry::Played { player, card, how } => {
                    let done = self.open.take();
                    if let Some(wrong) = done.and_then(|f| f.close(curses)) {
                        return Some(wrong);
                    }
                    let held = match how {
                        Play::Entered if from_hand == Some(*card) => Some(before.size(Loc::Hand(p)) - 1),
                        Play::Again => after_scholar,
                        _ => None,
                    };
                    // Not from the hand it may have come from the discard pile (Vassal).
                    if *how == Play::Entered && from_hand != Some(*card) {
                        left = left.saturating_sub(1);
                    }
                    let followed = *player == p
                        && other != Some(i)
                        && [id::HIDEOUT, id::SCHOLAR, id::OLD_WITCH].contains(card)
                        && reckless_pile(s) != Some(*card);
                    hideouts += u8::from(followed && *card == id::HIDEOUT);
                    others |= !(followed && *card == id::HIDEOUT);
                    after_scholar = None;
                    answer = None;
                    let text = match *card {
                        id::HIDEOUT => 1,
                        id::SCHOLAR => 7,
                        _ => 3,
                    };
                    self.open = followed.then_some(Followed {
                        card: *card,
                        due: cards_due(before, p, &log[..i], text),
                        drawn: 0,
                        left: left > 0,
                        drew_all: false,
                        discarded: 0,
                        held,
                        trashed: false,
                        victory: false,
                        cursed: false,
                        moat: super::shielded(before, p.other()),
                        holds: their_curses > 0,
                        asked: false,
                    });
                }
                // A turn that ends in the step: nothing from its Clean-up on is the play's.
                Entry::Moved { verb: Verb::Cleanup, .. } => {
                    if let Some(wrong) = self.open.take().and_then(|f| f.close(curses)) {
                        return Some(wrong);
                    }
                }
                Entry::Moved { player, verb, count, cards, .. } => {
                    let own = *player == p;
                    let is_curse = cards.as_slice() == [id::CURSE];
                    match verb {
                        Verb::Draw | Verb::SetAside if own => left = left.saturating_sub(*count),
                        Verb::Discard | Verb::DiscardTogether | Verb::Gain | Verb::GainFromTrash if own => {
                            left += count
                        }
                        _ => {}
                    }
                    if *verb == Verb::Gain && cards.contains(&id::CURSE) {
                        curses = curses.saturating_sub(1);
                    }
                    if let Some(chosen) = answer.filter(|_| *verb != Verb::Shuffle) {
                        let trash = *verb == Verb::Trash;
                        let due = chosen != Choice::Stop;
                        if due && !(trash && !own && *count == 1 && is_curse && chosen == Choice::Card(id::CURSE))
                            || !due && trash
                        {
                            return Some(format!("Old Witch: {chosen:?} answered and {player:?} {verb:?} {cards:?}"));
                        }
                        answer = None;
                    } else if d.kind.asker == Asker::Card(id::OLD_WITCH) && *verb == Verb::Trash && is_curse {
                        return Some("Old Witch trashed a second Curse".to_string());
                    }
                    // A Curse just gained that a Watchtower trashes was not in the hand.
                    if *verb == Verb::Trash && !own && is_curse && causes[i] != Some(id::WATCHTOWER) {
                        their_curses = their_curses.saturating_sub(1);
                    }
                    // The question comes once the windows of the Curse's gain have closed, and Sewers
                    // can trash the last Curse in one of them.
                    if let Some(f) = self.open.as_mut().filter(|f| f.cursed) {
                        f.holds = their_curses > 0;
                    }
                    let Some(f) = &mut self.open else { continue };
                    match (f.card, verb) {
                        (_, Verb::Shuffle) => {}
                        // Past its own cards, the draw is that of the card around it.
                        (_, Verb::Draw) if own && f.drawn == f.due && (mate || goes_on_around(before, f.card)) => {
                            f.drew_all = true;
                        }
                        (_, Verb::Draw) if own && !f.drew_all => {
                            f.drawn += count;
                            f.left = left > 0;
                            f.holds = their_curses > 0;
                        }
                        (id::SCHOLAR, Verb::Discard | Verb::DiscardTogether) if own && f.drawn == 0 => {
                            f.discarded += count;
                            f.left = left > 0;
                        }
                        (id::HIDEOUT, Verb::Trash) if own && !f.trashed => {
                            if *count != 1 {
                                return Some(format!("Hideout trashed {count} cards"));
                            }
                            f.trashed = true;
                            f.drew_all = true;
                            f.victory = cards.iter().any(|&k| types(before, p, k).has(Types::VICTORY));
                        }
                        // In a possessed turn the possessor gains it. One with a cause is that card's.
                        (id::HIDEOUT, Verb::Gain) if f.trashed && is_curse && causes[i].is_none() => f.cursed = true,
                        (id::OLD_WITCH, Verb::Reveal) if !own && cards.contains(&id::MOAT) => f.moat = true,
                        (id::OLD_WITCH, Verb::Gain) if !own && is_curse => {
                            f.cursed = true;
                            f.drew_all = true;
                            f.holds = their_curses > 0;
                        }
                        _ => f.drew_all |= f.drawn > 0,
                    }
                }
                _ => {}
            }
            if let Some(f) = self.open.filter(|f| f.card == id::SCHOLAR) {
                after_scholar = Some(f.drawn);
            }
        }
        if answer.is_some_and(|chosen| chosen != Choice::Stop) {
            return Some("Old Witch: a Curse chosen and none trashed".to_string());
        }
        // Two Actions a play of Hideout, where the step holds no other play and ends in the turn.
        if hideouts > 0 && !others && s.turn.number == before.turn.number {
            let spent = u8::from(d.kind.asker == Asker::Turn(Phase::Action) && d.kind.step == 0);
            let instead = u8::from((d.kind.step, c) == (2, Choice::Card(id::ENCHANTRESS)));
            let want = before.turn.actions - spent + super::actions_due(before, 2 * hideouts + instead);
            if s.turn.actions != want {
                return Some(format!("Hideout: {} Actions, {want} by the count", s.turn.actions));
            }
        }
        let next = s.decision();
        if let Some(f) = &mut self.open {
            f.asked |= next.is_some_and(|n| n.kind.asker == Asker::Card(id::OLD_WITCH) && n.subject == victim);
        }
        let over = next.is_none_or(|n| matches!(n.kind.asker, Asker::Turn(_)) && n.kind.step == 0);
        over.then(|| self.open.take()).flatten().and_then(|f| f.close(curses))
    }

    fn counted(
        &mut self,
        judged: Option<Judged>,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
    ) -> Option<String> {
        let next = s.decision().map(|d| (d.kind.asker, d.kind.step));
        let trading = next == Some((Asker::Card(id::SEA_TRADE), 0));
        let played = match (d.kind.asker, c) {
            (Asker::Turn(Phase::Action), Choice::Card(card)) if d.kind.step == 0 => Some(card),
            _ => self.direct,
        };
        self.direct = played.filter(|&k| next == Some((Asker::Card(k), 0)));
        if d.kind.asker == Asker::Card(id::SEA_TRADE) {
            let (n, picked) = self.trade?;
            let picked = picked + u8::from(matches!(c, Choice::Card(_)));
            self.trade = trading.then_some((n, picked));
            // Picks go in kind order, so a set closes by itself once no kind is left to pick.
            return (picked > n).then(|| format!("Sea Trade trashes {picked} cards, {n} Actions in play"));
        }
        let j = judged?;
        let p = before.turn.player;
        let asks_again = next == Some((Asker::Card(j.card), 0));
        let at_a_turn = matches!(next, Some((Asker::Turn(_), 0)));
        if s.turn.number != before.turn.number || !(at_a_turn || asks_again) {
            return None;
        }
        let (mut hand, mut actions, mut buys, mut coins) = counters(before, p);
        actions -= j.spent;
        let left = before.size(Loc::Deck(p)) + before.size(Loc::Discard(p));
        // Read from before the step: a step can end the turn. The card played by the choice is
        // in play after it.
        let mut cards = in_play(before, p);
        if [id::ARISTOCRAT, id::ARTIST, id::RICE].contains(&j.card) {
            match cards.iter_mut().find(|c| c.0 == j.card) {
                Some(c) => c.1 += 1,
                None => cards.push((j.card, 1)),
            }
        }
        let mut draws = 0;
        match j.card {
            id::ARISTOCRAT => {
                hand -= 1;
                let n = cards.iter().find(|&&(k, _)| k == id::ARISTOCRAT).map_or(0, |&(_, n)| n);
                match n {
                    1 | 5 => actions += 3 * j.times,
                    2 | 6 => draws = 3 * u16::from(j.times),
                    3 | 7 => coins += coins_due(before, 3 * u16::from(j.times)),
                    4 | 8 => buys += 3 * j.times,
                    _ => {}
                }
            }
            id::ARTIST => {
                hand -= 1;
                actions += j.times;
                draws = cards.iter().filter(|c| c.1 == 1).count() as u16 * u16::from(j.times);
            }
            id::RICE => {
                hand -= 1;
                let all = Cell::new(0);
                cards.iter().for_each(|&(k, _)| all.set(all.get() | types(before, p, k).0));
                buys += j.times;
                coins += coins_due(before, u16::from(all.get().count_ones() as u8 * j.times));
            }
            id::RICE_BROKER => {
                let trashed = j.trashed?;
                // In a possessed turn the possessor is asked where a Fortress goes.
                if trashed == id::FORTRESS && before.turn.controller != p {
                    return None;
                }
                hand -= u16::from(trashed != id::FORTRESS);
                let t = types(before, p, trashed);
                draws = 2 * u16::from(t.has(Types::TREASURE)) + 5 * u16::from(t.has(Types::ACTION));
                draws += super::draws_when_trashed(trashed) as u16;
            }
            _ => {
                let n: u8 = cards.iter().filter(|&&(k, _)| types(before, p, k).has(Types::ACTION)).map(|c| c.1).sum();
                draws = u16::from(n);
                buys -= 1;
                coins = coins.saturating_sub(info(j.card).cost.unwrap_or_default().coins.into());
                if trading {
                    self.trade = Some((n, 0));
                } else if n > 0 && hand + cards_due(before, p, &[], draws).min(left) > 0 {
                    return Some(format!("Sea Trade asked no trash with {n} Actions in play"));
                }
            }
        }
        hand += cards_due(before, p, &[], draws).min(left);
        let gave = super::villages::gave(before, s, (d, c), log);
        // What the card gives comes unless a Snowy Village forbids it.
        let kept = before.turn.actions - j.spent;
        let actions = kept + super::actions_due(before, actions - kept);
        let want = (hand, actions, buys, coins + super::coins_due(before, gave));
        let has = counters(s, p);
        // Priest pays for the card a Rice Broker trashed (`villages::priests_paid`).
        let priests = super::villages::priests_paid(before, s, log);
        let paid = has.3.checked_sub(want.3).is_some_and(|more| priests.contains(&more));
        ((has.0, has.1, has.2) != (want.0, want.1, want.2) || !paid)
            .then(|| format!("{}: hand, Actions, Buys and coins {has:?}, {want:?} by the count", j.card.name()))
    }
}
