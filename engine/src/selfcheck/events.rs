//! What the Menagerie Events count, apart from the cards: read from the choices and the public
//! log, never from an Event's own frames. What each purchase gains, the Buys and coins it leaves,
//! the piles Populate takes from, Enhance's cost limit, and Desperation's one purchase a turn.
//! The Horses in their pile are `MenagerieRecord`'s, which this record tells what to take.

use super::columns::{heading, heading_slot, left_in_pile};
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Cost, Player, Slot, Types};
use crate::state::State;
use crate::turn::{EngineFrame, Phase, Step as Planned, TurnKind, When};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// A step as `MenagerieRecord::stepped` receives it.
pub(super) struct Step<'a> {
    pub(super) before: &'a State,
    pub(super) s: &'a State,
    pub(super) d: Decision,
    pub(super) c: Choice,
    pub(super) log: &'a [Entry],
}

/// Whether the game has an Event whose gains and purchase this record reads in the log.
pub(super) fn reads_moves(s: &State) -> bool {
    s.landscapes.ids.as_slice().iter().any(|&c| recorded(c))
}

/// Whether this record counts the Event: those of another set have records of their own.
fn recorded(event: CardId) -> bool {
    super::MENAGERIE_EVENTS.iter().any(|&n| n == event.name())
}

/// The gains a purchase's text makes by itself, in order.
#[derive(Clone, Copy, Debug)]
struct Due {
    event: CardId,
    gainer: Player,
    want: [CardId; 6],
    len: u8,
    made: u8,
    /// The cards of these a Watchtower trashed.
    sent: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct EventRecord {
    /// The turn in which Desperation was bought last.
    desperate: Option<u16>,
    /// The turn, the Buys, and the coins held and still to come, that Desperation leaves once the
    /// window of its gain has asked, with the gain windows open under it.
    leaves: Option<(u16, u8, (u16, u16), usize)>,
    /// The gains a purchase is still to make.
    due: Option<Due>,
    /// Populate: the piles to take from, a bit per slot, and those picked.
    piles: Option<u64>,
    picked: u64,
    /// Enhance: the dearest card its trash lets the buyer gain.
    cap: Option<Cost>,
    wrong: Option<&'static str>,
}

impl EventRecord {
    /// One answer; `named`: the card it names as it was then.
    pub(super) fn see(&mut self, s: &State, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        if (d.kind.asker, d.kind.step, c) == (Asker::Card(id::WATCHTOWER), 0, Choice::Mode(0)) {
            if let Some(due) = self.due.as_mut().filter(|due| due.gainer == d.subject) {
                due.sent += 1;
            }
        }
        let (Asker::Card(by), Choice::Card(card)) = (d.kind.asker, c) else { return };
        match (by, d.kind.step) {
            (id::POPULATE, 0) => {
                let bit = s.slot_of(card).map_or(0, |k| 1u64 << heading_slot(s, k).index());
                if self.picked & bit != 0 {
                    self.wrong = Some("Populate took from one pile twice");
                }
                self.picked |= bit;
            }
            (id::ENHANCE, 0) => {
                if named.is_some_and(|(t, _)| t.has(Types::VICTORY)) {
                    self.wrong = Some("Enhance trashed a Victory card");
                }
                self.cap = named.map(|(_, cost)| cost.plus(2));
            }
            (id::ENHANCE, 1) => {
                let fits = self.cap.take().zip(named).is_some_and(|(cap, (_, cost))| cost.le(cap));
                if !fits {
                    self.wrong = Some("Enhance gained a card above its limit");
                }
            }
            _ => {}
        }
    }

    /// The first difference after a step, and the Horses a purchase made in it gains.
    pub(super) fn stepped(&mut self, step: Step<'_>, horses: Option<u8>) -> (u8, Option<String>) {
        let Step { before, s, d, c, log } = step;
        let buyer = before.turn.player;
        let possessed = before.turn.kind == TurnKind::Possessed;
        let gainer = if possessed { buyer.other() } else { buyer };
        let same_turn = super::turn_goes_on(before, s);
        if let (Some((_, _, (coins, _), _)), true) = (&mut self.leaves, c.is_token_move(d.kind)) {
            *coins = super::after_token(before, c, *coins);
        }
        let left = |card: CardId| before.slot_of(card).map_or(0, |k| before.count(Loc::Supply, k));
        let gained: Vec<(Player, CardId)> = log
            .iter()
            .filter_map(|e| match e {
                Entry::Moved { player, verb: Verb::Gain, cards, .. } => Some(cards.iter().map(|&c| (*player, c))),
                _ => None,
            })
            .flatten()
            .collect();
        let horses = horses.unwrap_or(0);
        let mut wrong = self.wrong.map(str::to_string);
        let mut took = 0;
        let bought = log.iter().find_map(|e| match *e {
            Entry::Bought { event, .. } if recorded(event) => Some(event),
            _ => None,
        });
        let gains_of = |event: CardId| -> Option<Vec<CardId>> {
            let horse = |n: u8| vec![id::HORSE; usize::from(n.min(horses))];
            Some(match event {
                id::RIDE | id::DEMAND => horse(1),
                id::STAMPEDE => horse(if before.size(Loc::InPlay(buyer)) <= 5 { 5 } else { 0 }),
                id::ALLIANCE => [id::PROVINCE, id::DUCHY, id::ESTATE, id::GOLD, id::SILVER, id::COPPER]
                    .into_iter()
                    .filter(|&c| left(c) > 0)
                    .collect(),
                id::TOIL | id::GAMBLE | id::MARCH | id::ENHANCE | id::DESPERATION => Vec::new(),
                _ => return None,
            })
        };
        if let Some(event) = bought {
            match event {
                id::RIDE | id::DEMAND | id::BARGAIN => took = 1,
                id::STAMPEDE if before.size(Loc::InPlay(buyer)) <= 5 => took = 5,
                id::POPULATE => {
                    let action = |k: &Slot| {
                        before.in_supply(*k)
                            && before.count(Loc::Supply, *k) > 0
                            && info(heading(before.id(*k))).types.has(Types::ACTION)
                    };
                    let piles = before.kinds.slots().filter(action).map(|k| heading_slot(before, k));
                    self.piles = Some(piles.fold(0, |m, k| m | 1 << k.index()));
                }
                id::DESPERATION => {
                    if self.desperate.replace(before.turn.number) == Some(before.turn.number) {
                        wrong = Some("Desperation bought twice in one turn".to_string());
                    }
                }
                _ => {}
            }
            if let (Some(gains), true) = (gains_of(event), same_turn) {
                let mut want = [id::HORSE; 6];
                want[..gains.len()].copy_from_slice(&gains);
                self.due = Some(Due { event, gainer, want, len: gains.len() as u8, made: 0, sent: 0 });
            }
            let one_looked = before.size(Loc::Deck(buyer)) + before.size(Loc::Discard(buyer)) > 0;
            let discards = log.iter().filter(|e| matches!(e, Entry::Moved { verb: Verb::DiscardFromDeck, .. }));
            if event == id::GAMBLE && discards.count() != usize::from(one_looked) {
                wrong = Some("Gamble discarded another number of cards than one".to_string());
            }
            if same_turn {
                let extra = u8::from(matches!(event, id::TOIL | id::GAMBLE));
                let cost = info(event).cost.map_or(0, |c| u16::from(c.coins));
                let has = (s.turn.buys, s.turn.coins);
                let want = (before.turn.buys - 1 + extra, before.turn.coins - cost);
                if matches!(c, Choice::Card(e) if e == event) && has != want {
                    wrong = Some(format!("{event:?} left {has:?} Buys and coins, {want:?} by its text"));
                }
            }
        }
        let waiting = || {
            let gain = |f: &&Frame| matches!(f, Frame::Engine(EngineFrame::Step(Planned::Gain { .. })));
            s.stack.as_slice().iter().filter(gain).count()
        };
        if let Some(mut due) = self.due.take() {
            // Growth's cards are not in this log: one of them can be the last of a pile the text names
            // later.
            let gone = |c: CardId| s.slot_of(c).is_some_and(|k| s.in_supply(k) && s.count(Loc::Supply, k) == 0);
            let skip = |due: &mut Due, next: Option<CardId>| {
                let rest = due.want[usize::from(due.made)..usize::from(due.len)].iter();
                due.made += rest.take_while(|&&c| Some(c) != next && gone(c)).count() as u8;
            };
            for &(p, c) in &gained {
                if p == due.gainer {
                    skip(&mut due, Some(c));
                }
                if p == due.gainer && due.made < due.len && c == due.want[usize::from(due.made)] {
                    due.made += 1;
                } else {
                    wrong = Some(format!("{:?} gained {c:?} for {p:?}, not by its text", due.event));
                }
            }
            if waiting() > 0 && s.turn.number == before.turn.number {
                self.due = Some(due);
            } else {
                skip(&mut due, None);
                if due.made != due.len {
                    wrong = Some(format!("{:?} made {} gains, {} by its text", due.event, due.made, due.len));
                }
                // Horses onto the deck: they lie on top, unless a possessed turn took them.
                if matches!(due.event, id::STAMPEDE | id::DEMAND) && !possessed && same_turn {
                    let on_top = |i| before.slot_of(id::HORSE) == s.known_top(buyer, i);
                    if !(0..due.len - due.sent).all(on_top) {
                        wrong = Some(format!("{:?} left no Horses on top of the deck", due.event));
                    }
                }
            }
        }
        if let Some((turn, buys, (coins, due), _)) = self.leaves.filter(|l| !super::asks_above(s, When::Gain, l.3)) {
            self.leaves = None;
            let want = (buys, coins + super::coins_due(before, due));
            let has = (s.turn.buys, s.turn.coins);
            if turn == s.turn.number && has != want {
                wrong = Some(format!("Desperation left {has:?} Buys and coins, {want:?} by its text"));
            }
        }
        let asker = s.decision().map(|d| (d.kind.asker, d.kind.step));
        let answered = same_turn && !c.is_token_move(d.kind);
        if let (Asker::Card(id::DESPERATION), 0, true) = (d.kind.asker, d.kind.step, answered) {
            let got = c == Choice::Card(id::CURSE) && !possessed && left(id::CURSE) > 0;
            let has = (s.turn.buys, s.turn.coins);
            let (buys, coins, due) = (before.turn.buys + u8::from(got), before.turn.coins, 2 * u16::from(got));
            let want = (buys, coins + super::coins_due(before, due));
            if super::opened(before, s, When::Gain) {
                let outer = super::outer_windows(before, s, When::Gain);
                self.leaves = Some((s.turn.number, buys, (coins, due), outer));
            } else if has != want {
                wrong = Some(format!("Desperation left {has:?} Buys and coins, {want:?} by its text"));
            }
        }
        if let (Asker::Card(id::DEMAND), 0, Choice::Card(card), true) = (d.kind.asker, d.kind.step, c, same_turn) {
            // A gained Port or Experiment brings a second one.
            let most = left(card).min(if [id::PORT, id::EXPERIMENT].contains(&card) { 2 } else { 1 });
            // The card's own trigger can gain other cards in the same step: Border Village and
            // Farmland do, and Souk trashes cards whose triggers may. A gained Crumbling Castle
            // brings a Silver. The gains of a gained Cursed Village's Hex are not in `log`.
            let brings = [id::BORDER_VILLAGE, id::FARMLAND, id::SOUK].contains(&card);
            let silver = card == id::CRUMBLING_CASTLE && gained.contains(&(gainer, id::SILVER));
            let own = gained.iter().filter(|&&g| g == (gainer, card)).count();
            let counted = own >= usize::from(most.min(1))
                && own <= usize::from(most)
                && (brings || own + usize::from(silver) == gained.len());
            // A gained Inn shuffles itself into the deck: all that is left to see is that it did
            // not go to the discard pile. A Hex can move what lies on the deck after the gain.
            let inn = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::Gain, cards, top: None, .. } if cards.contains(&id::INN));
            let hexed = log.iter().any(|e| matches!(e, Entry::Received { player, .. } if *player == buyer));
            let on_top = possessed
                || most == 0
                || hexed
                || s.known_top(buyer, 0) == before.slot_of(card)
                || card == id::INN && log.iter().any(inn);
            if !counted || !on_top {
                wrong = Some(format!("Demand gained {gained:?}, not {card:?} onto the deck"));
            }
        }
        let populating = |f: &Frame| f.card() == Some(id::POPULATE);
        let phase = asker == Some((Asker::Turn(Phase::Buy), 0));
        if self.piles.is_some() && (phase || !s.stack.as_slice().iter().any(populating)) {
            let piles = self.piles.take().unwrap_or(0);
            let picked = std::mem::take(&mut self.picked);
            let skipped = |k: Slot| piles >> k.index() & 1 != 0 && picked >> k.index() & 1 == 0;
            if picked & !piles != 0 || before.kinds.slots().any(|k| skipped(k) && left_in_pile(s, s.id(k)) > 0) {
                wrong = Some(format!("Populate took from {picked:#b}, the Action piles were {piles:#b}"));
            }
        }
        (took, wrong)
    }
}
