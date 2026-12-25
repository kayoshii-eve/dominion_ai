//! The self-check's record of what the cards of pool 63 give and gain, written out here apart from
//! the cards (`docs/rules/cards/hinterlands.md`, `docs/rules/cards/intrigue.md`): the counters
//! and the draws after a play, the coins of Mining Village and Nomads (`gave`, which the other
//! records that compare coins read too), which cards Border Village, Farmland and Inn may pick, and
//! that Inn's picks go into a shuffled deck. Bridge's and Highway's cost cut is `TurnCounts`, the
//! own triggers `TriggerRecord`, Farmland's points `recount`.
//!
//! Not judged: a step that ends its turn (the counters are the next turn's), a play in the same
//! step as a card not named in `play_gives`, and the first pass of a Reckless Mining Village or Inn,
//! whose second one may or may not follow in the step.

use crate::decision::{Asker, Choice, Decision, DecisionKind};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Cost, Player, Slot, Types};
use crate::state::State;
use crate::turn::{About, EngineFrame, Phase, Step, When};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

use super::{chooses_way, mate_left, ran_on, reckless_pile};

/// Cards whose questions end in no coins but those of the card gained or trashed.
const COINLESS: [CardId; 8] =
    [id::BORDER_VILLAGE, id::CHAPEL, id::DEVELOP, id::FARMLAND, id::REMODEL, id::SOUK, id::UPGRADE, id::WORKSHOP];

#[derive(Clone, Debug, Default)]
pub(super) struct VillageRecord {
    /// Border Villages gained and picks made for them, since the last settling.
    gained: u32,
    picked: u32,
    /// Souks gained and cards their player picked to trash, since then too.
    souks: u32,
    trashed: u32,
    /// The cost Farmland's pick must have, from the trash until the pick, and how much less cards cost
    /// then: the Inventor that gained the Farmland cuts the costs after it.
    two_more: Option<(Cost, u8)>,
    wrong: Option<String>,
}

impl VillageRecord {
    pub(super) fn reads_moves(s: &State) -> bool {
        // The Ruins and the Knights give what `play_gives` counts; a Cultist stands for the Ruins.
        let shuffled = [id::CULTIST, super::knights::KNIGHTS[0]];
        let cards = [id::BORDER_VILLAGE, id::BRIDGE, id::FARMLAND, id::INN, id::MINING_VILLAGE, id::NOMADS, id::SOUK];
        cards.iter().chain(&shuffled).any(|&c| s.slot_of(c).is_some())
    }

    /// A choice, the run loop's own too. `s`: the state before the step; `named`: the types and
    /// the cost of the card chosen, when it was asked.
    pub(super) fn see(&mut self, s: &State, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        let (Asker::Card(by), Choice::Card(card), Some((types, cost))) = (d.kind.asker, c, named) else { return };
        let fits = match (by, d.kind.step) {
            (id::BORDER_VILLAGE, 0) => {
                self.picked += 1;
                s.slot_of(by).is_some_and(|b| cost.lt(s.cost_of(b)))
            }
            (id::FARMLAND, 0) => {
                self.two_more = Some((cost.plus(2), s.turn.cheaper));
                true
            }
            (id::FARMLAND, 1) => self.two_more.take().is_some_and(|t| t.0 == cost) && card != id::FARMLAND,
            (id::INN, 1) => types.has(Types::ACTION),
            (id::SOUK, 0) => {
                self.trashed += 1;
                true
            }
            _ => true,
        };
        if !fits && self.wrong.is_none() {
            self.wrong = Some(format!("{} picked {}, which it may not", by.name(), card.name()));
        }
    }

    /// The first difference in the step the agent's choice `c` of `d` made, from `before` to
    /// `s`, showing `log`.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
    ) -> Option<String> {
        if !Self::reads_moves(s) {
            return None;
        }
        if let Some(wrong) = self.wrong.take() {
            return Some(wrong);
        }
        for e in log {
            if let Entry::Moved { verb: Verb::Gain, cards, .. } = e {
                self.gained += cards.iter().filter(|&&c| c == id::BORDER_VILLAGE).count() as u32;
                self.souks += cards.iter().filter(|&&c| c == id::SOUK).count() as u32;
            }
        }
        // A step can stop in the Clean-up of its own turn, with the counters reset.
        let same_turn = super::turn_goes_on(before, s) && s.turn.phase != Phase::Cleanup;
        if same_turn && !c.is_token_move(d.kind) {
            if let Some(wrong) = counters(before, s, d, c, log) {
                return Some(wrong);
            }
        }
        inn_discards(before, d, log).or_else(|| inn_shuffles(s, d, c, log)).or_else(|| self.required(before, s))
    }

    /// Both picks are required while a card fits. Read once the turn's own decision is back, or the turn
    /// has ended: none of its windows is open then, whatever the next one asks first. That step took its
    /// cost cuts along, and can have put cards back on their piles: the costs, and the piles that were
    /// empty, are then those before it.
    fn required(&mut self, before: &State, s: &State) -> Option<String> {
        let ended = !super::turn_goes_on(before, s);
        let turn_asks = |k: DecisionKind| matches!(k.asker, Asker::Turn(_)) && k.step == 0;
        if !ended && !s.decision().is_some_and(|d| turn_asks(d.kind)) && s.status().over().is_none() {
            return None;
        }
        let (gained, picked) = (std::mem::take(&mut self.gained), std::mem::take(&mut self.picked));
        let (souks, trashed) = (std::mem::take(&mut self.souks), std::mem::take(&mut self.trashed));
        if trashed > 2 * souks {
            return Some(format!("{souks} Souks gained trashed {trashed} cards"));
        }
        let two_more = self.two_more.take();
        let at = if ended { before } else { s };
        let pile = |fits: &dyn Fn(Slot) -> bool| {
            let left = |k| s.count(Loc::Supply, k) > 0 && before.count(Loc::Supply, k) > 0;
            let mut kinds = s.kinds.slots().filter(|&k| s.in_supply(k) && left(k));
            kinds.any(fits)
        };
        if gained > picked {
            let limit = s.slot_of(id::BORDER_VILLAGE).map(|k| at.cost_of(k))?;
            if pile(&|k| at.cost_of(k).lt(limit)) {
                return Some(format!("{gained} Border Villages gained gave {picked} cards"));
            }
        }
        let (cost, cheaper) = two_more?;
        let mut then = *at;
        then.turn.cheaper = cheaper;
        let fits = |k: Slot| then.cost_of(k) == cost && s.id(k) != id::FARMLAND;
        pile(&fits).then(|| format!("Farmland gained nothing for {cost:?}"))
    }
}

/// Inn's play discards two cards, or the whole hand when it holds fewer, once the last is picked.
fn inn_discards(before: &State, d: Decision, log: &[Entry]) -> Option<String> {
    if (d.kind.asker, d.kind.step) != (Asker::Card(id::INN), 0) {
        return None;
    }
    let left = log.iter().find_map(|e| match e {
        Entry::Moved { player, verb: Verb::Discard | Verb::DiscardTogether, count, .. } if *player == d.subject => {
            Some(*count)
        }
        _ => None,
    })?;
    let due = before.size(Loc::Hand(d.subject)).min(2);
    (left != due).then(|| format!("Inn discarded {left} cards, {due} due"))
}

/// Inn's answer after its gain: the Action picked goes onto the deck, shown, and the stop shuffles.
fn inn_shuffles(s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
    if (d.kind.asker, d.kind.step) != (Asker::Card(id::INN), 1) || c.is_token_move(d.kind) {
        return None;
    }
    // The shuffle takes in the cards its player has set aside.
    if s.size(Loc::Aside(d.subject)) > 0 {
        return Some("Inn asked with cards set aside".to_string());
    }
    let first = log.iter().find_map(|e| match e {
        Entry::Moved { player, verb, cards, .. } if *player == d.subject => Some((*verb, cards.as_slice())),
        _ => None,
    });
    let did = match (c, first) {
        (Choice::Card(card), Some((Verb::DiscardToDeckShown, cards))) => cards == [card],
        // The log has no entry for the shuffle: nobody knows a card of the deck, unless the step
        // went on to move or show some. The cards its player looks at lie apart, on top.
        (Choice::Stop, None) => {
            let looked = super::favors::apart(s, d.subject);
            (looked..looked + 5).all(|i| s.known_top(d.subject, i).is_none())
        }
        (Choice::Stop, Some(_)) => true,
        _ => false,
    };
    (!did).then(|| format!("Inn: {c:?} answered and {first:?} followed"))
}

/// The coins the step from `before` to `s` owes the turn's player for Nomads gained or trashed and
/// for a Mining Village its own offer trashed, wherever the step stopped: those of the cards that
/// `log` shows moved, less what a window still holds back, and what one held back before. The -1
/// coin token takes one of them (`coins_due`).
pub(super) fn gave(before: &State, s: &State, (d, c): (Decision, Choice), log: &[Entry]) -> u16 {
    // Procession trashes one too, for no coins.
    let offered = (d.kind.asker, c) == (Asker::Card(id::MINING_VILLAGE), Choice::Mode(1));
    let moved: usize = log
        .iter()
        .map(|e| match e {
            Entry::Moved { player, verb, cards, .. } if *player == before.turn.player => {
                let pays = |c: CardId| match verb {
                    Verb::Gain | Verb::Trash | Verb::TrashTogether | Verb::TrashFromDeck => c == id::NOMADS,
                    Verb::TrashThis => c == id::NOMADS || offered && c == id::MINING_VILLAGE,
                    _ => false,
                };
                cards.iter().filter(|&&c| pays(c)).count()
            }
            _ => 0,
        })
        .sum();
    (2 * moved as u16 + held_back(before)).saturating_sub(held_back(s))
}

/// The coins of `gave` whose card has moved and whose window still asks something first.
fn held_back(s: &State) -> u16 {
    let asking = s.decision().map(|d| d.kind.asker);
    let stack = s.stack.as_slice();
    let waits = |(i, f): (usize, &Frame)| match f {
        Frame::Engine(EngineFrame::Window(w)) => match w.about {
            About::Moved(m) => m.own && s.id(m.card) == id::NOMADS && m.by.player() == s.turn.player,
            _ => false,
        },
        // Below another frame it is the one that waits for the trash.
        f => {
            f.card() == Some(id::MINING_VILLAGE)
                && !(i + 1 == stack.len() && asking == Some(Asker::Card(id::MINING_VILLAGE)))
        }
    };
    2 * stack.iter().enumerate().filter(|&f| waits(f)).count() as u16
}

/// The most coins Priest's effects for the trashes of the turn can pay the turn's player in the
/// step: two from each one waiting for each of the player's cards that the step trashed, or whose
/// trash window was still to be answered before it. A bound and not a full count: which of those
/// windows paid in the step is not read.
fn priest_owes_at_most(before: &State, log: &[Entry]) -> i64 {
    let open = trash_windows(before);
    2 * i64::from(priests_waiting(before)) * (i64::from(trashed_by(before.turn.player, log)) + open as i64)
}

/// The coins Priest's effects can have paid in the step: all of them, or up to all where a trash
/// window that was or is open can hold some back.
pub(super) fn priests_paid(before: &State, s: &State, log: &[Entry]) -> std::ops::RangeInclusive<u16> {
    let most = priest_owes_at_most(before, log) as u16;
    let held = trash_windows(before) + trash_windows(s) > 0;
    (if held { 0 } else { most })..=most
}

/// The trash windows of the turn's player still to be answered.
fn trash_windows(s: &State) -> usize {
    let p = s.turn.player;
    s.stack
        .as_slice()
        .iter()
        .map(|f| match f {
            Frame::Engine(EngineFrame::Window(w)) if w.when == When::Trash && w.player == p => 1,
            Frame::Engine(EngineFrame::WindowEach { when: When::Trash, player, n, .. }) if *player == p => {
                usize::from(*n)
            }
            _ => 0,
        })
        .sum()
}

/// The Priests whose effect for the trashes of the turn waits: plays of one kind are one entry.
pub(super) fn priests_waiting(s: &State) -> u16 {
    s.pending.entries().iter().filter(|e| e.frame.is_some_and(|f| f.card() == Some(id::PRIEST))).map(|e| e.count).sum()
}

/// The cards `p` trashed by `log`.
pub(super) fn trashed_by(p: Player, log: &[Entry]) -> u16 {
    log.iter()
        .map(|e| match e {
            Entry::Moved {
                player,
                verb: Verb::Trash | Verb::TrashTogether | Verb::TrashFromDeck | Verb::TrashThis,
                count,
                ..
            } if *player == p => *count,
            _ => 0,
        })
        .sum()
}

/// The Debt of both players.
fn debt(s: &State) -> i64 {
    s.tokens.iter().map(|t| i64::from(t.debt)).sum()
}

/// What one pass of a card's instructions gives before it asks anything: Actions, Buys, coins and
/// cards drawn, by its text; Souk then loses a coin a card in hand. `None` for a card not written out here.
fn play_gives(card: CardId) -> Option<[u16; 4]> {
    Some(match card {
        id::ABANDONED_MINE => [0, 0, 1, 0],
        id::RUINED_LIBRARY => [0, 0, 0, 1],
        id::RUINED_MARKET => [0, 1, 0, 0],
        id::RUINED_VILLAGE => [1, 0, 0, 0],
        id::CULTIST | id::SIR_DESTRY => [0, 0, 0, 2],
        id::DAME_MOLLY => [2, 0, 0, 0],
        id::DAME_SYLVIA => [0, 0, 2, 0],
        id::SIR_BAILEY => [1, 0, 0, 1],
        id::SIR_MARTIN => [0, 2, 0, 0],
        id::DAME_ANNA | id::DAME_JOSEPHINE | id::DAME_NATALIE | id::SIR_MICHAEL | id::SIR_VANDER => [0; 4],
        id::BRIDGE => [0, 1, 1, 0],
        id::NOMADS => [0, 1, 2, 0],
        id::SOUK => [0, 1, 7, 0],
        id::MINING_VILLAGE | id::BORDER_VILLAGE => [2, 0, 0, 1],
        id::INN => [2, 0, 0, 2],
        id::THRONE_ROOM | id::KINGS_COURT => [0; 4],
        id::ROYAL_CARRIAGE => [1, 0, 0, 0],
        _ => return None,
    })
}

/// Whether no card around the decision of `s` gives coins once it goes on, and a window that asks
/// is one of a gain, a trash or a call.
fn no_coins_around(s: &State, c: Choice) -> bool {
    let calls = c == Choice::Card(id::ROYAL_CARRIAGE)
        && s.decision().is_some_and(|d| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 1)));
    let coinless = |card: CardId| COINLESS.contains(&card) || card == id::MINING_VILLAGE;
    s.stack.as_slice().iter().all(|f| match f {
        Frame::Engine(EngineFrame::Playing { me, follow, .. }) => *follow == 0 || coinless(s.id(me.card())),
        Frame::Engine(EngineFrame::Resolved { me, plays_left, .. } | EngineFrame::NextPlay { me, plays_left, .. }) => {
            *plays_left == 0 || coinless(s.id(me.card()))
        }
        Frame::Engine(EngineFrame::Window(w)) => matches!(w.when, When::Gain | When::Trash) || calls,
        Frame::Engine(EngineFrame::Step(Step::Counter(_))) => false,
        f => f.card().is_none_or(coinless),
    })
}

/// The cards whose instructions run in the step that answered `d` with `c`, each with whether it
/// left the hand in the step. In a game with a Way an Action played waits for its Way choice, and
/// runs in the step that declines the Way.
fn run_in(before: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<Vec<(CardId, bool)>> {
    let mut run = Vec::new();
    if (d.kind.step, c) == (2, Choice::Stop) && matches!(d.kind.asker, Asker::Turn(_)) {
        run.push((before.id(chooses_way(before)?), false));
    }
    for e in log {
        let Entry::Played { card, how, .. } = e else { continue };
        // A call puts the Carriage into play and plays the other card again.
        if (d.kind.step, c, *card) == (1, Choice::Card(id::ROYAL_CARRIAGE), id::ROYAL_CARRIAGE) {
            continue;
        }
        if !super::asks_way(before, before.turn.player) {
            run.push((*card, *how == crate::view::Play::Entered));
        } else if !info(*card).types.has(Types::ACTION) {
            return None;
        }
    }
    Some(run)
}

/// Souk's place to pay Debt before its coins go: the decision after its one own pick (Q-0021).
fn pays_before_loss(d: Decision) -> bool {
    (d.kind.asker, d.kind.step) == (Asker::Card(id::SOUK), 1)
}

/// Whether the step that goes on from Souk's place loses the coins and does nothing more: no play
/// lies under it that would run in the same step.
fn loses_alone(before: &State) -> bool {
    let quiet = |f: &Frame| match f {
        Frame::Engine(f) => matches!(
            f,
            EngineFrame::ActionPhase(_)
                | EngineFrame::Resolved { plays_left: 0, .. }
                | EngineFrame::MayAct(_)
                | EngineFrame::Step(Step::Counter(_))
        ),
        f => f.card() == Some(id::SOUK),
    };
    reckless_pile(before) != Some(id::SOUK) && before.stack.as_slice().iter().all(quiet)
}

/// Actions, Buys, coins and draws of a step whose every play is of a card in `play_gives`, and the
/// coins of a purchase, of an answer to a card in `COINLESS` or Mining Village, and of a window.
fn counters(before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
    let p = before.turn.player;
    let own = d.kind.step == 0 && matches!(d.kind.asker, Asker::Turn(_));
    let host = match d.kind.asker {
        Asker::Card(by) if [id::THRONE_ROOM, id::KINGS_COURT].contains(&by) => Some(by),
        _ => None,
    };
    let declines = matches!(d.kind.asker, Asker::Turn(_)) && (d.kind.step, c) == (2, Choice::Stop);
    let plays = own && d.kind.asker == Asker::Turn(Phase::Action) && c != Choice::Stop || declines || host.is_some();
    let goes_on = pays_before_loss(d) && c == Choice::Stop;
    let paid = match (d.kind.asker, c) {
        _ if goes_on => loses_alone(before).then(Cost::default),
        (Asker::Turn(Phase::Buy), Choice::Card(card)) if own && !info(card).types.has(Types::EVENT) => {
            before.slot_of(card).map(|k| before.cost_of(k))
        }
        (Asker::Card(by), _) if COINLESS.contains(&by) || by == id::MINING_VILLAGE => {
            no_coins_around(before, c).then(Cost::default)
        }
        // Effects of a turn's start give coins of their own (`OwedRecord`).
        (Asker::Turn(phase), _) if d.kind.step == 1 && phase != Phase::Start => {
            no_coins_around(before, c).then(Cost::default)
        }
        _ if plays => Some(Cost::default()),
        _ => None,
    }?;
    let run = run_in(before, d, c, log)?;
    // A card around the play can go on in the step.
    if host.is_some_and(|by| ran_on(before, s, by)) || declines && run.first().is_some_and(|r| ran_on(before, s, r.0)) {
        return None;
    }
    if plays && run.is_empty() && !super::asks_way(before, p) {
        return None;
    }
    // An Attack's instructions wait while a player hit may still react to the play.
    let reacting = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Window(w)) if w.when == When::AttackPlayed);
    if s.stack.as_slice().iter().any(reacting) {
        return None;
    }
    let pile = |c: CardId| before.slot_of(c).map(|k| before.pile_of(k));
    let mut held = i64::from(before.size(Loc::Hand(p)));
    let mut coins = i64::from(before.turn.coins) - i64::from(paid.coins);
    let ([mut actions, mut buys], mut draws) = ([0i64; 2], 0);
    let mut dues = Vec::new();
    if goes_on {
        coins = (coins - held).max(0);
    }
    // The -1 coin token takes a coin of the first ones.
    let mut token = before.has_minus_coin(p);
    let mut earn = |n: u16| i64::from(n) - i64::from(n > 0 && std::mem::take(&mut token));
    for &(card, entered) in &run {
        held -= i64::from(entered);
        // The Trait is on a pile, and a Knight's pile holds ten names.
        let again = reckless_pile(before).is_some_and(|c| pile(c) == pile(card));
        // A Reckless Mining Village stops its first pass at its question. Where no question is
        // left open, for an Inn, and for an Attack whose victim may be asked, one pass or two may
        // have run.
        let asking = card == id::MINING_VILLAGE && s.decision().is_some_and(|d| d.kind.asker == Asker::Card(card));
        let attacks = card == id::CULTIST || super::knights::KNIGHTS.contains(&card);
        let unsaid = card == id::INN || attacks || card == id::MINING_VILLAGE && !asking;
        // A Souk's loss waits while its player has Debt to pay with the coins it gave.
        let waits = card == id::SOUK && s.decision().is_some_and(pays_before_loss);
        if again && unsaid || draws > 0 && card == id::SOUK {
            return None;
        }
        let earlier = draws;
        for _ in 0..1 + u8::from(again && !asking && !waits) {
            let [a, b, gives, drawn] = play_gives(card)?;
            (actions, buys, draws) = (actions + i64::from(a), buys + i64::from(b), draws + drawn);
            coins += earn(gives);
            if card == id::SOUK {
                let owes = s.tokens[p.index()].debt > 0 && held > 0;
                if waits != owes {
                    return Some(format!("Souk took {held} coins, Debt to pay {owes}, asked first {waits}"));
                }
                if !waits {
                    coins = (coins - held).max(0);
                }
            }
        }
        dues.push((card, draws - earlier));
    }
    // Debt is paid off a coin at a time, by the run loop where nothing else is legal.
    let paid_off = debt(before) + i64::from(paid.debt) - debt(s);
    coins += earn(gave(before, s, (d, c), log)) - paid_off;
    let got = i64::from(s.turn.coins);
    // Priest pays in twos; the -1 coin token can take one of them.
    let more = got - coins;
    let priests = (0..=priest_owes_at_most(before, log)).contains(&more);
    if !priests || more % 2 != 0 && !before.has_minus_coin(p) {
        return Some(format!("{got} coins after {c:?} of {:?}, {coins} due", d.kind.asker));
    }
    // A First Mate around the play draws once it is done.
    if !plays || run.is_empty() || mate_left(before, s) {
        return None;
    }
    let spent = i64::from(own);
    let want = [i64::from(before.turn.actions) - spent + actions, i64::from(before.turn.buys) + buys];
    let has = [i64::from(s.turn.actions), i64::from(s.turn.buys)];
    let drawn: u16 = log
        .iter()
        .map(|e| match e {
            Entry::Moved { player, verb: Verb::Draw, count, .. } if *player == p => *count,
            _ => 0,
        })
        .sum();
    let due = can_draw(before, p, log, &dues, declines);
    (has != want || drawn != due).then(|| {
        format!("{c:?} left {has:?} Actions and Buys and drew {drawn}, {want:?} and {due} of {draws} by {run:?}")
    })
}

/// The cards the plays of `dues`, each with its own number, draw together: each as many as the deck and the
/// discard pile hold when it comes, with what an Inn before it discarded. `declines`: the first was
/// played before the step, and its Way is declined in it.
fn can_draw(before: &State, p: Player, log: &[Entry], dues: &[(CardId, u16)], declines: bool) -> u16 {
    let mut there = before.size(Loc::Deck(p)) + before.size(Loc::Discard(p));
    let (mut token, mut due) = (u16::from(before.has_minus_card(p)), 0);
    let mut draw = |n: u16, there: u16| {
        let lost = token.min(n);
        token -= lost;
        due += (n - lost).min(there);
    };
    let mut dues = dues.iter().peekable();
    if let Some(d) = dues.next_if(|_| declines) {
        draw(d.1, there);
    }
    for e in log {
        match e {
            Entry::Played { card, .. } => {
                if let Some(d) = dues.next_if(|d| d.0 == *card) {
                    draw(d.1, there);
                }
            }
            Entry::Moved { player, verb: Verb::Draw, count, .. } if *player == p => {
                there = there.saturating_sub(*count)
            }
            Entry::Moved { player, verb: Verb::Discard | Verb::DiscardTogether, count, .. } if *player == p => {
                there += count;
            }
            _ => {}
        }
    }
    dues.for_each(|d| draw(d.1, there));
    due
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::{card, Game, P0, P1};

    /// With Debt the loss waits: the record counts the seven alone at the play, the payments, and
    /// the loss at the step that goes on.
    #[test]
    fn a_souk_s_coins_are_counted_at_the_play_and_after_the_payments() {
        let mut g = Game::new(&["Souk"]);
        g.ask_everything();
        g.arrange(P0, &[id::SOUK, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.set_debt(P0, 3);
        for c in [card(id::SOUK), Choice::PAY_DEBT, Choice::Stop] {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            let log = g.logged(c);
            assert_eq!(counters(&before, &g.s, d, c, &log), None, "{c:?}");
            let mut wrong = g.s;
            wrong.turn.coins += 1;
            assert_eq!(counters(&before, &wrong, d, c, &log).is_some(), c != Choice::PAY_DEBT, "{c:?}");
        }
        assert_eq!(g.coins(), 4);
    }

    /// P0's Action phase with a Poet that takes the last Sun and `hand`.
    fn omen(prophecy: &str, piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let k = crate::setup::Kingdom::from_names(&[&["Poet"], piles].concat(), &[prophecy]).expect("runs");
        let mut g = Game::of(k, crate::state::Rules::default(), 17);
        g.arrange(P0, &[&[id::POET], hand].concat(), &[&[id::COPPER, id::GOLD], top].concat(), &[], &[]);
        g.action_phase();
        g.set_sun(1);
        g.play(id::POET);
        g
    }

    /// A Royal Carriage that a Border Village gains at the start of a turn is no call: Fishing Village's
    /// coin comes in the step that answers it.
    #[test]
    fn a_royal_carriage_gained_as_the_turn_starts_is_not_called() {
        let mut g = omen(
            "Kind Emperor",
            &["Fishing Village", "Border Village", "Royal Carriage"],
            &[id::FISHING_VILLAGE],
            &[id::COPPER; 12],
        );
        g.step(card(id::POET));
        g.play(id::FISHING_VILLAGE);
        while !matches!(g.asks(), Some((P0, Asker::Turn(Phase::Start), _))) {
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        for c in [id::KIND_EMPEROR, id::BORDER_VILLAGE, id::ROYAL_CARRIAGE].map(card) {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            let log = g.logged(c);
            assert_eq!(counters(&before, &g.s, d, c, &log), None, "{c:?}");
        }
        assert_eq!((g.turn().0, g.coins()), (P0, 1));
    }

    /// An Inn that Growth brings while a Lookout holds two cards apart shuffles the cards under them: its
    /// player still knows the two, and no card below.
    #[test]
    fn an_inn_gained_under_a_lookout_leaves_the_cards_looked_at() {
        let top = [&[id::COPPER; 2][..], &[id::ESTATE; 4]].concat();
        let mut g = omen("Growth", &["Lookout", "Inn", "Market Square"], &[id::LOOKOUT, id::MARKET_SQUARE], &top);
        g.play(id::LOOKOUT);
        while !matches!(g.asks(), Some((P0, Asker::Card(id::INN), 1))) {
            let legal = g.legal();
            let next = [id::INN, id::GROWTH, id::MARKET_SQUARE, id::COPPER].map(card);
            g.step(next.into_iter().find(|c| legal.contains(c)).expect("one of them"));
        }
        let d = g.s.decision().expect("a decision");
        let log = g.logged(Choice::Stop);
        assert_eq!(inn_shuffles(&g.s, d, Choice::Stop, &log), None);
        g.show_top(P0, 3);
        assert!(inn_shuffles(&g.s, d, Choice::Stop, &log).is_some(), "a card under the two is known");
    }

    /// The second of two Inns draws the cards the first discarded: a draw too few is reported.
    #[test]
    fn a_draw_the_second_inn_leaves_out_is_reported() {
        let mut g = Game::new(&["Inn", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::INN, id::ESTATE, id::DUCHY], &[], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        let (before, d, c) = (g.s, g.s.decision().expect("a decision"), card(id::INN));
        let mut log = g.logged(c);
        assert_eq!(counters(&before, &g.s, d, c, &log), None);
        let drawn = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::Draw, .. });
        log.remove(log.iter().rposition(drawn).expect("a draw"));
        assert!(counters(&before, &g.s, d, c, &log).is_some());
    }

    /// A kingdom whose only counted cards are Knights is read too: a Buy too few is reported.
    #[test]
    fn a_knight_s_play_is_counted_without_a_village() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::SIR_MARTIN], &[], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        let (before, d) = (g.s, g.s.decision().expect("a decision"));
        let log = g.logged(card(id::SIR_MARTIN));
        let mut wrong = g.s;
        wrong.turn.buys -= 1;
        assert!(VillageRecord::default().differs(&before, &wrong, d, card(id::SIR_MARTIN), &log).is_some());
        assert_eq!(VillageRecord::default().differs(&before, &g.s, d, card(id::SIR_MARTIN), &log), None);
    }

    /// A waiting Priest does not switch the comparison off: two coins for the one trash are due at
    /// most, so a third, or an odd one, is reported.
    #[test]
    fn a_wrong_count_is_reported_while_a_priest_waits() {
        let mut g = Game::new(&["Priest", "Chapel"]);
        g.ask_everything();
        g.arrange(P0, &[id::PRIEST, id::CHAPEL, id::ESTATE, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::PRIEST);
        g.step(card(id::ESTATE));
        g.play(id::CHAPEL);
        // The trash of Chapel's pick, and then its window, where Priest pays.
        for c in [card(id::COPPER), card(id::PRIEST)] {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            let log = g.logged(c);
            assert_eq!(counters(&before, &g.s, d, c, &log), None, "{c:?}");
            for more in [1, 3] {
                let mut wrong = g.s;
                wrong.turn.coins += more;
                assert!(counters(&before, &wrong, d, c, &log).is_some(), "{c:?} and {more} more");
            }
        }
        assert_eq!(g.coins(), 4);
    }

    /// A wrong coin of each kind of step is reported, and the engine's own step is not.
    #[test]
    fn a_wrong_count_is_reported() {
        let check = |g: &mut Game, c: Choice| {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            let log = g.logged(c);
            assert_eq!(counters(&before, &g.s, d, c, &log), None);
            let mut wrong = g.s;
            wrong.turn.coins += 1;
            assert!(counters(&before, &wrong, d, c, &log).is_some(), "{c:?}");
            if matches!(d.kind.asker, Asker::Turn(Phase::Action)) {
                let mut wrong = g.s;
                wrong.turn.buys += 1;
                assert!(counters(&before, &wrong, d, c, &log).is_some(), "{c:?}");
            }
        };
        for hand in [id::BRIDGE, id::NOMADS, id::SOUK] {
            let mut g = Game::new(&[hand.name()]);
            g.arrange(P0, &[hand, id::ESTATE], &[], &[], &[]);
            g.action_phase();
            check(&mut g, card(hand));
        }
        let mut g = Game::new(&["Mining Village"]);
        g.arrange(P0, &[id::MINING_VILLAGE], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::MINING_VILLAGE);
        check(&mut g, Choice::Mode(1));
        let mut g = Game::new(&["Nomads"]);
        g.buy_phase(P0, &[id::COPPER]);
        g.add_coins(4);
        g.set_buys(2);
        check(&mut g, card(id::NOMADS));
    }
}
