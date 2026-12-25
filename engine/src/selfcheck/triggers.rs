//! The self-check's record of the cards that act when they are gained or trashed themselves, and
//! of the Reactions and calls beside them. The moves are read from the public log and the answers
//! from the choices; the engine's count of the triggers it fired is compared with them.

use crate::decision::{Asker, Choice, Decision};
use crate::frame::{Frame, Measure};
use crate::ids::{id, CardId, Player, Types};
use crate::state::State;
use crate::turn::{About, EngineFrame, Phase, Step, When};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// The cards with a trigger of their own, written out here apart from the cards: those that act
/// when trashed, with the pause each asks at and its position (Rats draws, Nomads pays), and those that act
/// when gained.
const TRASHED: [(CardId, Option<u8>); 5] = [
    (id::RATS, None),
    (id::SQUIRE, Some(1)),
    (id::HUNTING_GROUNDS, Some(0)),
    (id::CATACOMBS, Some(1)),
    (id::NOMADS, None),
];
const GAINED: [CardId; 7] = [id::LOST_CITY, id::PORT, id::NOMADS, id::BORDER_VILLAGE, id::FARMLAND, id::INN, id::SOUK];
/// Those of the piles of several kinds, whose effects `ColumnRecord` counts, Cultist and Sir Vander, and
/// Fortress, whose return `TrashRecord` counts: only that each trigger fires once a move is compared here.
const TRASHED_APART: [CardId; 5] = [id::CRUMBLING_CASTLE, id::CULTIST, id::SIR_VANDER, id::SILK_MERCHANT, id::FORTRESS];
const GAINED_APART: [CardId; 14] = [
    id::LACKEYS,
    id::SPICES,
    id::SILK_MERCHANT,
    id::DUCAT,
    id::SKULK,
    id::CURSED_VILLAGE,
    id::FLAG_BEARER,
    id::EMPORIUM,
    id::CRUMBLING_CASTLE,
    id::HAUNTED_CASTLE,
    id::SPRAWLING_CASTLE,
    id::GRAND_CASTLE,
    id::FORUM,
    id::VILLA,
];

/// The Reactions that leave the hand, and what each brings its player.
const REACTIONS: [(CardId, CardId, usize); 2] = [(id::MARKET_SQUARE, id::GOLD, 1), (id::BEGGAR, id::SILVER, 2)];

/// Games whose kingdom had one of these cards, and what the cards did. Printed only when a game
/// had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Triggers {
    pub games: u64,
    /// Cards trashed and gained that act on it, in the order of `TRASHED` and `GAINED`.
    pub trashed: [u64; 5],
    pub gained: [u64; 7],
    /// Second Ports, which bring none.
    pub plain_ports: u64,
    /// Of the cards trashed, those of a possessed player.
    pub possessed: u64,
    /// Cards with a trigger trashed at once with another such card.
    pub together: u64,
    /// Market Squares and Beggars discarded in reply, and of them those right after another of the
    /// same kind.
    pub reactions: [u64; 2],
    pub again: [u64; 2],
    /// Calls of Coin of the Realm, and of them those after an Action that had left play.
    pub calls: u64,
    pub calls_gone: u64,
}

impl Triggers {
    pub(super) fn absorb(&mut self, later: &Triggers) {
        let Triggers { games, trashed, gained, plain_ports, possessed, together, reactions, again, calls, calls_gone } =
            *later;
        self.games += games;
        self.trashed.iter_mut().zip(trashed).for_each(|(n, x)| *n += x);
        self.gained.iter_mut().zip(gained).for_each(|(n, x)| *n += x);
        self.plain_ports += plain_ports;
        self.possessed += possessed;
        self.together += together;
        self.reactions.iter_mut().zip(reactions).for_each(|(n, x)| *n += x);
        self.again.iter_mut().zip(again).for_each(|(n, x)| *n += x);
        self.calls += calls;
        self.calls_gone += calls_gone;
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct TriggerRecord {
    /// The Reaction discarded with another of its kind in hand, while what it brought asks, and
    /// the height of the stack at that answer: its own event's window on top.
    offers: Option<(usize, Player, usize)>,
    pub(super) counts: Triggers,
    /// Triggers due by the log: when trashed, when gained, when discarded those that were shown, and
    /// when discarded from play those that went onto the deck, by the player each acts for.
    due: [[u64; Player::COUNT]; 4],
    /// For each card of `TRASHED`, the copies each player trashed less the answers to its pause.
    unasked: [[i64; Player::COUNT]; 5],
    /// Lost Cities gained whose draw has not come, by the player who draws. It is the next move, but
    /// for the effects the gainer may put before it: in a turn in which one was made, it comes in
    /// the same windows.
    city: [u64; Player::COUNT],
    /// The reaction the step in progress began with, and the one the step before did.
    reaction: Option<(usize, Player)>,
    last: Option<(usize, Player)>,
}

impl TriggerRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<TriggerRecord> {
        let cards = TRASHED.iter().map(|t| t.0).chain(GAINED).chain(REACTIONS.iter().map(|r| r.0));
        cards
            .chain([id::COIN_OF_THE_REALM, id::TUNNEL, id::VILLA, id::TREASURY, id::FORTRESS])
            .any(|c| s.slot_of(c).is_some())
            .then(|| TriggerRecord { counts: Triggers { games: 1, ..Triggers::default() }, ..TriggerRecord::default() })
    }

    /// `s`: the state the decision was asked in, or `None` for one the run loop answered itself.
    pub(super) fn see(&mut self, s: Option<&State>, d: Decision, c: Choice) {
        if let Asker::Card(by) = d.kind.asker {
            let asked = TRASHED.iter().position(|&t| t == (by, Some(d.kind.step)));
            if let Some(i) = asked {
                self.unasked[i][d.subject.index()] -= 1;
            }
            return;
        }
        let (Choice::Card(c), 1, Some(s)) = (c, d.kind.step, s) else { return };
        if let Some(i) = REACTIONS.iter().position(|r| r.0 == c) {
            self.reaction = Some((i, d.subject));
            self.counts.reactions[i] += 1;
            self.counts.again[i] += u64::from(self.last == self.reaction);
        }
        if c == id::COIN_OF_THE_REALM {
            self.counts.calls += 1;
            let gone = match s.stack.last() {
                Some(Frame::Engine(EngineFrame::Window(w))) => {
                    matches!(w.about, About::Play(r) if s.zones.find(r).is_none())
                }
                _ => false,
            };
            self.counts.calls_gone += u64::from(gone);
        }
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`, with their
    /// `causes` (`Beside`). `fired`: the engine's measurements of the game so far. `listened`: an
    /// effect that acts in gain windows has been made this turn (`ListenerRecord::made_in`), or the
    /// other player left one (`cursing`).
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        (log, causes): (&[Entry], &[Option<CardId>]),
        fired: &Measure,
        listened: bool,
    ) -> Option<String> {
        self.last = self.reaction.take();
        if let Some(e) = self.last.and_then(|(i, p)| reacted(before, s, (log, causes), i, p)) {
            return Some(e);
        }
        // The window of what the Reaction brings asks before its own event offers the next.
        let held = |&(i, p): &(usize, Player)| {
            before.slot_of(REACTIONS[i].0).is_some_and(|k| before.count(Loc::Hand(p), k) > 1)
        };
        let height = |s: &State| s.stack.as_slice().len();
        // The last copy in hand goes to this event: one below it has none left to offer. What the
        // state holds later does not say so, a hand is discarded when the turn ends.
        if let Some(last) = self.last.filter(|l| !held(l)) {
            self.offers.take_if(|o| (o.0, o.1) == last);
        }
        let next = self.last.filter(held).map(|(i, p)| (i, p, height(before))).or(self.offers.take());
        // Another effect can take the other copy while its offer waits: Sewers trashes it under the
        // window of a Gold a Watchtower trashed. A hand the Clean-up discarded tells nothing.
        let left = |&(i, p, _): &(usize, Player, usize)| {
            let reaction = REACTIONS[i].0;
            let cleaned = log.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. }));
            let trashed = log.iter().any(|e| {
                matches!(e, Entry::Moved { player, verb: Verb::Trash, cards, .. }
                    if *player == p && cards.contains(&reaction))
            });
            s.slot_of(reaction).is_some_and(|k| s.count(Loc::Hand(p), k) == 0) && (trashed || !cleaned)
        };
        if let Some((i, p, own)) = next.filter(|n| !left(n)) {
            if height(s) > own {
                self.offers = next;
            } else if let Some(e) = offered_again(s, i, p) {
                return Some(e);
            }
        }
        if let Some(e) = drew_a_card_looked_at(before, s, log) {
            return Some(e);
        }
        let mut lodged = false;
        for (i, e) in log.iter().enumerate() {
            let Entry::Moved { player, verb, cards, .. } = e else { continue };
            // Trappers' Lodge acts in the window of the Lost City's own gain: on that card, for the
            // player who gained it. The draw comes after it, in the same windows.
            let lodge = *verb == Verb::TakeMoved
                && cards[..] == [id::LOST_CITY]
                && self.city[player.other().index()] > 0
                && super::has_landscape(before, id::TRAPPERS_LODGE);
            lodged |= lodge;
            // The gainer's yes to another card that puts the Lost City on the deck comes before it too.
            let put = lodge || *verb == Verb::TakeMoved && causes[i].is_some();
            if *verb != Verb::Shuffle && !put {
                if *verb == Verb::Draw && self.city[player.index()] > 0 {
                    self.city[player.index()] -= 1;
                } else if !listened {
                    if let Some(e) = self.city_owes(before, s, log) {
                        return Some(e);
                    }
                }
            }
            match verb {
                Verb::Trash | Verb::TrashFromDeck | Verb::TrashTogether | Verb::TrashThis => {
                    self.trashed(before, *player, cards);
                }
                Verb::RevealDiscarded => self.due[2][player.index()] += 1,
                // No Treasury is gained while a card is discarded from play, so no Watchtower moves one.
                Verb::TakeMoved if before.turn.phase == Phase::Cleanup && cards[..] == [id::TREASURY] => {
                    self.due[3][player.index()] += 1;
                }
                Verb::Gain | Verb::GainFromTrash => cards.iter().for_each(|&c| {
                    let city = super::cards_due(before, player.other(), &log[..i], 1);
                    self.gained(*player, c, causes[i], city.into());
                }),
                _ => {}
            }
        }
        let quiet =
            s.decision().is_none_or(|d| matches!(d.kind, k if k.step == 0 && matches!(k.asker, Asker::Turn(_))));
        if !quiet {
            return None;
        }
        // Without a listener the draw may still come as the next step's first move.
        if listened || lodged {
            if let Some(e) = self.city_owes(before, s, log) {
                return Some(e);
            }
        }
        if fired.own_fired != self.due {
            return Some(format!("own triggers fired {:?}, by the moves {:?}", fired.own_fired, self.due));
        }
        let pile = |c: CardId| s.slot_of(c).is_some_and(|k| s.count(Loc::Supply, k) > 0);
        let attacks = s.kinds.slots().any(|k| s.types_of(k).has(Types::ATTACK) && s.in_supply(k) && pile(s.id(k)));
        for ((c, _), left) in TRASHED.into_iter().zip(&mut self.unasked) {
            // A gain with no card to choose asks nothing.
            let must_ask = match c {
                id::RATS | id::NOMADS => false,
                id::SQUIRE => attacks,
                id::CATACOMBS => pile(id::COPPER) || pile(id::CURSE),
                _ => true,
            };
            if left.iter().any(|&n| n < 0 || must_ask && n > 0) {
                return Some(format!("{}: trashed and not asked about {left:?} times by each player", c.name()));
            }
            *left = [0; Player::COUNT];
        }
        None
    }

    /// A draw a Lost City owes a player with cards to draw. Nothing is owed after it.
    fn city_owes(&mut self, before: &State, s: &State, log: &[Entry]) -> Option<String> {
        let owed = std::mem::take(&mut self.city);
        let p = [Player::P0, Player::P1]
            .into_iter()
            .find(|p| owed[p.index()] > 0 && has_cards(before, *p) && has_cards(s, *p))?;
        Some(format!("{p:?} drew nothing for a Lost City: {log:?}"))
    }

    fn trashed(&mut self, before: &State, p: Player, cards: &[CardId]) {
        let apart = cards.iter().filter(|c| TRASHED_APART.contains(c)).count();
        self.due[0][p.index()] += apart as u64;
        let mut acting = 0;
        // Its own trigger takes the Flag, which `OwnedRecord` follows.
        self.due[0][p.index()] += cards.iter().filter(|&&c| c == id::FLAG_BEARER).count() as u64;
        for i in cards.iter().filter_map(|&c| TRASHED.iter().position(|t| t.0 == c)) {
            acting += 1;
            self.counts.trashed[i] += 1;
            self.due[0][p.index()] += 1;
            self.unasked[i][p.index()] += 1;
            let t = &before.turn;
            self.counts.possessed += u64::from(t.player == p && t.controller != p);
        }
        self.counts.together += if acting > 1 { acting } else { 0 };
    }

    /// `by`: what brought the card. `city`: the cards a gained Lost City has the other player draw.
    fn gained(&mut self, p: Player, c: CardId, by: Option<CardId>, city: u64) {
        // A gained Experiment brings a second one, which brings none and so fires nothing.
        if c == id::EXPERIMENT {
            self.due[1][p.index()] += u64::from(by != Some(id::EXPERIMENT));
            return;
        }
        // The report counts the nine cards only. What a card of `GAINED_APART` does at a gain is
        // judged elsewhere: Skulk's Gold by `OwedRecord`, Cursed Village's Hex by `HexRecord`.
        if GAINED_APART.contains(&c) {
            self.due[1][p.index()] += 1;
            return;
        }
        let Some(i) = GAINED.iter().position(|&g| g == c) else { return };
        if c == id::PORT && by == Some(id::PORT) {
            self.counts.plain_ports += 1;
            return;
        }
        if c == id::LOST_CITY {
            self.city[p.other().index()] += city;
        }
        self.counts.gained[i] += 1;
        self.due[1][p.index()] += 1;
    }
}

fn has_cards(s: &State, p: Player) -> bool {
    s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)) > 0
}

/// What is wrong after a Rats trashed from among cards its player looks at drew a card: the others
/// were not what it could draw (Q-0141), so the card discarded from the deck next is one of them,
/// or, when nothing moves any more, they lie on top. Their places among themselves say nothing.
fn drew_a_card_looked_at(before: &State, s: &State, log: &[Entry]) -> Option<String> {
    let of = |e: &Entry| match e {
        Entry::Moved { player, verb, cards, .. } => Some((*player, *verb, cards.first().copied())),
        _ => None,
    };
    let moves: Vec<_> = log.iter().filter_map(of).collect();
    let drawn = |w: &[(Player, Verb, Option<CardId>)]| {
        w[0].1 == Verb::TrashFromDeck && w[0].2 == Some(id::RATS) && (w[1].0, w[1].1) == (w[0].0, Verb::Draw)
    };
    let at = moves.windows(2).position(drawn)?;
    let p = moves[at].0;
    // With nothing below the cards looked at, the Rats draws nothing, and a Draw after it is the
    // looking card's: Reckless follows it again in the same step, after they are back on top.
    let nothing_below = before.size(Loc::Deck(p)) == u16::from(before.looked(p)) && before.size(Loc::Discard(p)) == 0;
    let again = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Playing { .. }));
    if nothing_below && before.stack.as_slice().iter().any(again) {
        return None;
    }
    let known = |s: &State, n: u8| {
        let mut cards: Vec<_> = (0..n).filter_map(|i| s.known_top(p, i).map(|k| s.id(k))).collect();
        cards.sort_unstable();
        cards
    };
    // Looked at in this step, or before it.
    let mut rest = log
        .iter()
        .filter(|e| matches!(e, Entry::Moved { .. }))
        .take(at)
        .filter_map(|e| match e {
            Entry::Moved { player, verb: Verb::Look, cards, .. } if *player == p => Some(cards.clone()),
            _ => None,
        })
        .last()
        .unwrap_or_else(|| known(before, before.looked(p)));
    rest.sort_unstable();
    rest.remove(rest.iter().position(|&c| c == id::RATS)?);
    let kept = match moves.get(at + 2) {
        None => known(s, rest.len() as u8) == rest,
        Some(&(q, Verb::DiscardFromDeck, Some(c))) if q == p => rest.contains(&c),
        Some(_) => true,
    };
    (!kept).then(|| format!("{p:?} drew one of {rest:?}, which lie apart, for a Rats: {log:?}"))
}

/// What is wrong after `p` discarded the Reaction `REACTIONS[i]` with another in hand: the same event offers it next. One a later instruction draws (Pooka's) comes too late.
fn offered_again(s: &State, i: usize, p: Player) -> Option<String> {
    let reaction = REACTIONS[i].0;
    let asked =
        s.decision().is_some_and(|d| d.subject == p && matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 1)))
            && s.legal().contains(Choice::Card(reaction));
    (!asked).then(|| format!("{p:?} holds another {} and is not offered it", reaction.name()))
}

/// What is wrong with the answer of `p` that chose the Reaction `REACTIONS[i]`: its discard, then
/// at once as many of the cards it brings as the pile has, and no more unless another gain waited.
/// `causes` tells the Gold of a Sir Vander, whose trash the Reaction answers, from the Reaction's.
fn reacted(
    before: &State,
    s: &State,
    (log, causes): (&[Entry], &[Option<CardId>]),
    i: usize,
    p: Player,
) -> Option<String> {
    let (reaction, brings, n) = REACTIONS[i];
    let of =
        |e: &Entry, v: Verb, c: CardId| matches!(e, Entry::Moved { verb, cards, .. } if *verb == v && cards[..] == [c]);
    let mut rest = log.iter().zip(causes).skip_while(|(e, _)| matches!(e, Entry::Chose(_)));
    let left = rest.next().is_some_and(|(e, _)| {
        of(e, Verb::Discard, reaction) && matches!(e, Entry::Moved { player, .. } if *player == p)
    });
    // What a possessed player would gain goes to the possessor.
    let gainer = if p == before.turn.player { before.turn.controller } else { p };
    let its = |e: &Entry| of(e, Verb::Gain, brings) && matches!(e, Entry::Moved { player, .. } if *player == gainer);
    let brought = rest.take_while(|(e, _)| its(e)).filter(|(_, &by)| by != Some(id::SIR_VANDER)).count();
    let due = before.slot_of(brings).map_or(0, |k| usize::from(before.count(Loc::Supply, k))).min(n);
    // The window of the first gain can ask before the next.
    let due = if brought > 0 && super::opened(before, s, When::Gain) { due.min(brought) } else { due };
    // One more of the same card can come in the step, where the run loop asks nothing: by what a card
    // below the window does next (Swindler's gain, Upgrade's when one card has the cost), by a gain
    // planned before it opened, by a play still to come, or by the last effect left in a gain window
    // below (Hoard's, Skulk's).
    let hoard = before.slot_of(id::HOARD).is_some_and(|k| before.count(Loc::InPlay(before.turn.player), k) > 0);
    let waits = |f: &Frame| match f {
        f if f.card().is_some() => true,
        Frame::Engine(EngineFrame::Step(Step::Gain { .. }) | EngineFrame::Playing { .. }) => true,
        Frame::Engine(EngineFrame::Resolved { plays_left, .. } | EngineFrame::NextPlay { plays_left, .. }) => {
            *plays_left > 0
        }
        Frame::Engine(EngineFrame::Window(w)) if w.when == When::Gain => {
            hoard || matches!(w.about, About::Moved(m) if before.id(m.card) == id::SKULK)
        }
        _ => false,
    };
    let more = brought > due && !before.stack.as_slice().iter().any(waits);
    (!left || brought < due || more)
        .then(|| format!("{p:?} answered with {}, {due} cards due: {log:?}", reaction.name()))
}
