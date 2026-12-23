//! What the cards that count something owe, worked out apart from the cards: Aristocrat,
//! Artist and Rice by the cards in play, Rice Broker by the types of the card it trashed, Sea
//! Trade by the Actions in play (`docs/rules/cards/rising_sun.md`). Each is judged when the
//! choice that sets it off leads straight to the next decision of a turn, or of the same card;
//! a play that stops on another question, any play in a game with a Way, and a Throne Room or
//! Rice Broker that another card played, is not judged.

use core::cell::Cell;

use super::{reckless_pile, TRIGGERS};
use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, info, CardId, Player, Types};
use crate::state::{Heir, State};
use crate::turn::Phase;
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
    pub(super) fn judges(&self, s: &State, d: Decision, c: Choice) -> Option<Judged> {
        let Choice::Card(card) = c else { return None };
        let judged = |card, times, spent, trashed| Some(Judged { card, times, spent, trashed });
        let again = |card| 1 + u8::from(reckless_pile(s) == Some(card));
        let way = s.has_way();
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
            let picked = picked + u8::from(c != Choice::Stop);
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
                    3 | 7 => coins += 3 * u16::from(j.times),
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
                coins += u16::from(all.get().count_ones() as u8 * j.times);
            }
            id::RICE_BROKER => {
                hand -= 1;
                let t = types(before, p, j.trashed?);
                draws = 2 * u16::from(t.has(Types::TREASURE)) + 5 * u16::from(t.has(Types::ACTION));
            }
            _ => {
                let n: u8 = cards.iter().filter(|&&(k, _)| types(before, p, k).has(Types::ACTION)).map(|c| c.1).sum();
                draws = u16::from(n);
                buys -= 1;
                coins = coins.saturating_sub(info(j.card).cost.unwrap_or_default().coins.into());
                if trading {
                    self.trade = Some((n, 0));
                } else if n > 0 && hand + draws.min(left) > 0 {
                    return Some(format!("Sea Trade asked no trash with {n} Actions in play"));
                }
            }
        }
        hand += draws.min(left);
        let want = (hand, actions, buys, coins);
        let has = counters(s, p);
        (has != want)
            .then(|| format!("{}: hand, Actions, Buys and coins {has:?}, {want:?} by the count", j.card.name()))
    }
}
