//! The self-check's record of the cards an effect moves on just after they were gained or discarded,
//! kept apart from the engine's windows and its mark of where a card lies: the gains, the discards
//! and the moves are read from each player's log, the answers from the choices. Each gain of a player
//! who holds a Watchtower is asked about at once, and none once an answer has moved its card. Each
//! answer moves its one card once, no card moves without one, and each Tunnel discarded is asked
//! about once while it lies in the discard pile.

use super::moved_b::PUTTERS;
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, CardId, Player};
use crate::state::State;
use crate::turn::{About, EngineFrame, Phase, Step as Planned, TurnKind, When};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// Games with a card that moves a gained one on, Tunnel or a card gained to the hand, and what they
/// did. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovedOn {
    pub games: u64,
    /// Gained cards an answer trashed, put on the deck, and left on the deck they were gained to.
    pub trashed: u64,
    pub decked: u64,
    pub stayed: u64,
    /// Tunnels discarded that could be shown, and those shown.
    pub tunnels: u64,
    pub shown: u64,
    /// Dens of Sin gained.
    pub dens: u64,
}

impl MovedOn {
    pub(super) fn absorb(&mut self, later: &MovedOn) {
        let MovedOn { games, trashed, decked, stayed, tunnels, shown, dens } = *later;
        self.games += games;
        self.trashed += trashed;
        self.decked += decked;
        self.stayed += stayed;
        self.tunnels += tunnels;
        self.shown += shown;
        self.dens += dens;
    }
}

/// The choice the step in progress began with.
#[derive(Clone, Copy, Debug)]
enum Answer {
    /// A Watchtower sends this gained card to the trash, or onto the deck.
    Trash(Player, CardId),
    Deck(Player, CardId),
    Tunnel(Player),
    /// A Treasury discarded from play goes onto the deck.
    Back(Player),
    /// A Favor puts the gained card onto the deck (Trappers' Lodge); `FavorRecord` follows it.
    Lodge(Player),
}

#[derive(Clone, Debug, Default)]
pub(super) struct MovedRecord {
    pub(super) counts: MovedOn,
    answer: Option<Answer>,
    /// The cards each player gained since the turn last asked, less those an answer moved and those
    /// that a shuffle took from the discard pile; and whether each was gained onto that pile.
    pub(super) gained: [Vec<(CardId, bool)>; Player::COUNT],
    /// Tunnels each player discarded since then, less the questions about one and those shuffled into
    /// the deck, which are lost.
    unasked: [i64; Player::COUNT],
    /// The Villas that moved themselves in the step.
    own_moves: Vec<(Player, CardId)>,
    /// The turn, its coins, and those for the cards Vault or Storeroom discarded, which come once the
    /// windows of those cards have asked; last, the discard windows open under them.
    coins: Option<(u16, (u16, u16), usize)>,
}

fn is(e: Option<&Entry>, p: Player, v: Verb, c: CardId) -> bool {
    matches!(e, Some(Entry::Moved { player, verb, cards, .. }) if (*player, *verb) == (p, v) && cards[..] == [c])
}

/// The card the nearest window is about.
pub(super) fn about(s: &State) -> Option<CardId> {
    s.stack.as_slice().iter().rev().find_map(|f| match f {
        Frame::Engine(EngineFrame::Window(w)) => match w.about {
            About::Moved(m) => Some(s.id(m.card)),
            _ => None,
        },
        _ => None,
    })
}

fn count(log: &[Entry], v: Verb) -> usize {
    log.iter().filter(|e| matches!(e, Entry::Moved { verb, .. } if *verb == v)).count()
}

impl MovedRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<MovedRecord> {
        [id::WATCHTOWER, id::TUNNEL]
            .into_iter()
            .chain(super::GAINED_TO_HAND)
            .chain(PUTTERS)
            .any(|c| s.slot_of(c).is_some() || super::has_landscape(s, c))
            .then(|| MovedRecord { counts: MovedOn { games: 1, ..Default::default() }, ..Default::default() })
    }

    /// A token moved, which can be in a window of the discard and moves a coin too.
    pub(super) fn token(&mut self, s: &State, c: Choice) {
        if let Some((_, (has, _), _)) = &mut self.coins {
            *has = super::after_token(s, c, *has);
        }
    }

    /// A choice returned to the caller, which every one of these is: each may be declined, or names
    /// one of two places. `s`: the state it was asked in.
    pub(super) fn see(&mut self, s: &State, d: Decision, c: Choice) {
        let p = d.subject;
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Card(id::WATCHTOWER), 0, Choice::Mode(to)) => {
                let Some(card) = about(s) else { return };
                self.answer = Some(if to == 0 { Answer::Trash(p, card) } else { Answer::Deck(p, card) });
            }
            (Asker::Turn(Phase::Cleanup), 1, Choice::Card(id::TREASURY)) => self.answer = Some(Answer::Back(p)),
            // The yes of the other cards that put a gained card on the deck (`MovedBRecord`).
            (Asker::Card(by), _, Choice::Mode(1)) if PUTTERS.contains(&by) => {
                let Some(card) = about(s) else { return };
                self.answer = Some(Answer::Deck(p, card));
            }
            (Asker::Turn(_), 1, Choice::Card(id::TRAPPERS_LODGE)) => self.answer = Some(Answer::Lodge(p)),
            (Asker::Turn(_), 1, _) if s.legal().contains(Choice::Card(id::TUNNEL)) => {
                self.unasked[p.index()] -= 1;
                self.counts.tunnels += 1;
                if c == Choice::Card(id::TUNNEL) {
                    self.answer = Some(Answer::Tunnel(p));
                }
            }
            _ => {}
        }
    }

    /// The first difference after the step from `before` to `s`, whose acts each player's log holds.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        logs: &[Vec<Entry>; Player::COUNT],
    ) -> Option<String> {
        let answered = self.answered(before, s, logs);
        for p in [Player::P0, Player::P1] {
            let log = &logs[p.index()];
            self.read(before, s, p, log);
            let pile = Loc::Discard(p);
            let more = |c: &CardId| before.slot_of(*c).is_some_and(|k| s.count(pile, k) > before.count(pile, k));
            if let Some(c) = super::GAINED_TO_HAND.iter().find(|c| more(c) && !log.iter().any(|e| discards(e, p))) {
                return Some(format!("{p:?} gained a {} to the discard pile", c.name()));
            }
        }
        if answered.is_some() {
            return answered;
        }
        if let Some((p, _)) =
            self.own_moves.drain(..).collect::<Vec<_>>().into_iter().find(|&(p, c)| self.take(p, c).is_none())
        {
            return Some(format!("a Villa went to {p:?}'s hand that was not just gained: {:?}", logs[p.index()]));
        }
        let offer = self.offered(before, s, logs);
        if offer.is_some() {
            return offer;
        }
        let paid = self.paid(before, s, d, &logs[before.turn.player.index()]);
        if paid.is_some() {
            return paid;
        }
        let over = s.turn.number != before.turn.number || s.status().over().is_some();
        let quiet = s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        if !quiet && !over {
            return None;
        }
        self.gained.iter_mut().for_each(Vec::clear);
        if !quiet {
            // The next turn has begun in the step, and what it gained at its start may be moved yet.
            for (p, log) in [Player::P0, Player::P1].into_iter().zip(logs) {
                self.gained[p.index()].extend(log.iter().flat_map(|e| match e {
                    Entry::Moved { player, verb: Verb::GainFromTrash, cards, top, .. } if *player == p => {
                        cards.iter().map(|&c| (c, top.is_some())).collect()
                    }
                    _ => Vec::new(),
                }));
            }
        }
        let unasked = std::mem::take(&mut self.unasked);
        (unasked != [0; Player::COUNT]).then(|| format!("Tunnels discarded less the questions about them: {unasked:?}"))
    }

    /// The decision that follows the step offers what is due and nothing else.
    fn offered(&self, before: &State, s: &State, logs: &[Vec<Entry>; Player::COUNT]) -> Option<String> {
        let asked = s.decision().filter(|d| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 1)));
        let offers =
            |p: Player, c: CardId| asked.is_some_and(|d| d.subject == p && s.legal().contains(Choice::Card(c)));
        for p in [Player::P0, Player::P1] {
            // Held before the step, until an act of the player's own log moves one.
            let mut held = before.slot_of(id::WATCHTOWER).is_some_and(|k| before.count(Loc::Hand(p), k) > 0);
            let log = &logs[p.index()];
            for (i, e) in log.iter().enumerate() {
                match e {
                    Entry::Moved { player, verb: Verb::Gain | Verb::GainFromTrash, cards, .. } if *player == p => {
                        // Nothing comes before the question but the next card of the pile.
                        let next = log[i + 1..].iter().all(|e| matches!(e, Entry::TurnedUp { .. }));
                        if held && !(next && offers(p, id::WATCHTOWER)) {
                            return Some(format!(
                                "{p:?} gained {cards:?} and is not asked for the Watchtower held: {log:?}"
                            ));
                        }
                    }
                    Entry::Moved { player, verb, cards, .. } if *player == p => {
                        held &= *verb != Verb::Cleanup && !cards.contains(&id::WATCHTOWER);
                    }
                    Entry::Played { player, card, .. } if *player == p => held &= *card != id::WATCHTOWER,
                    _ => {}
                }
            }
        }
        let p = asked?.subject;
        if offers(p, id::WATCHTOWER) {
            let card = about(s);
            if !card.is_some_and(|c| self.gained[p.index()].iter().any(|g| g.0 == c)) {
                return Some(format!("{p:?} is offered a Watchtower for {card:?}, which has gone"));
            }
        }
        (offers(p, id::TUNNEL) && self.unasked[p.index()] <= 0)
            .then(|| format!("{p:?} is offered a Tunnel that is not in the discard pile"))
    }

    /// The answer the step began with moves its card, and nothing else does.
    fn answered(&mut self, before: &State, s: &State, logs: &[Vec<Entry>; Player::COUNT]) -> Option<String> {
        let answer = self.answer.take();
        let log = match answer {
            Some(Answer::Trash(p, _) | Answer::Deck(p, _) | Answer::Tunnel(p) | Answer::Back(p) | Answer::Lodge(p)) => {
                &logs[p.index()]
            }
            None => &logs[0],
        };
        let wrong = |what: &str| Some(format!("{what}: {answer:?}, {log:?}"));
        // Both are public, so both logs hold them.
        let most = |v: Verb| logs.iter().map(|log| count(log, v)).max().unwrap_or(0);
        let (moves, shows) = (most(Verb::TakeMoved), most(Verb::RevealDiscarded));
        let mut due = (0, 0);
        match answer {
            Some(Answer::Trash(p, c)) => {
                if self.take(p, c).is_none() {
                    return wrong("a card trashed that was not just gained");
                }
                if !is(log.first(), p, Verb::Trash, c) || is(log.get(1), p, Verb::Trash, c) {
                    return wrong("a gained card not trashed once");
                }
                self.counts.trashed += 1;
            }
            Some(Answer::Deck(p, c)) => {
                let Some(gained) = self.take(p, c) else {
                    return wrong("a card put on the deck that was not just gained");
                };
                // A card looked at lies apart from the deck, and goes back on top of it once its effect
                // is over (W10 of `docs/rules/turn-structure.md`).
                let apart = |f: &Frame| match *f {
                    Frame::Engine(EngineFrame::Looked { player, n }) if player == p => n,
                    _ => 0,
                };
                let apart = before.stack.as_slice().iter().map(apart).max().unwrap_or(0);
                let top = |s: &State| s.known_top(p, apart).map(|k| s.id(k)) == Some(c);
                if (moves == 0 || c == id::VILLA) && top(before) {
                    // It has not left the place it was gained to, so the next effect may move it
                    // (Q-0541).
                    self.gained[p.index()].push(gained);
                    self.counts.stayed += 1;
                } else {
                    due.0 = 1;
                    self.counts.decked += 1;
                    // A gained Inn shuffles the deck in the same step when its player has nothing to
                    // show for it, and the log says nothing of that (Q-0193): the deck has one card more.
                    let deck = |s: &State| s.size(Loc::Deck(p));
                    let shuffled = c == id::INN && s.known_top(p, apart).is_none() && deck(s) == deck(before) + 1;
                    if !is(log.first(), p, Verb::TakeMoved, c) || log.len() == 1 && !top(s) && !shuffled {
                        return wrong("a gained card not put on the deck");
                    }
                }
            }
            Some(Answer::Tunnel(p)) => {
                due.1 = 1;
                self.counts.shown += 1;
                let gainer = if p == before.turn.player { before.turn.controller } else { p };
                // The Sky's Gift that discarded it gains a Gold too, in the same step.
                let gives = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Step(Planned::Gain { .. })));
                let more = before.stack.as_slice().iter().any(gives);
                let gold = before.slot_of(id::GOLD).is_some_and(|k| before.count(Loc::Supply, k) > 0);
                if !is(log.first(), p, Verb::RevealDiscarded, id::TUNNEL)
                    || is(log.get(1), gainer, Verb::Gain, id::GOLD) != gold
                    || !more && is(log.get(2), gainer, Verb::Gain, id::GOLD)
                {
                    return wrong("a Tunnel shown for no Gold");
                }
            }
            Some(Answer::Back(p)) => {
                due.0 = 1;
                if !is(log.first(), p, Verb::TakeMoved, id::TREASURY) {
                    return wrong("a Treasury not put on the deck");
                }
            }
            // A card gained onto the deck stays there.
            Some(Answer::Lodge(_)) => due.0 = moves.min(1),
            None => {}
        }
        // A gained Villa moves itself, at its gain or once what else waits there has acted, and so does a
        // trashed Fortress (`TrashRecord`). The answer's move is the first.
        let own: Vec<(Player, CardId)> = log
            .iter()
            .filter_map(|e| match e {
                Entry::Moved { player, verb: Verb::TakeMoved, cards, .. } => Some((*player, cards[0])),
                _ => None,
            })
            .skip(due.0)
            .filter(|m| m.1 == id::VILLA || m.1 == id::FORTRESS)
            .collect();
        self.own_moves = own.iter().copied().filter(|m| m.1 == id::VILLA).collect();
        if (moves - own.len(), shows) != due {
            return wrong("cards moved on or shown without an answer");
        }
        None
    }

    /// A coin for each card discarded comes after the windows of the discard.
    fn paid(&mut self, before: &State, s: &State, d: Decision, log: &[Entry]) -> Option<String> {
        let p = before.turn.player;
        if let Some((turn, (had, due), _)) = self.coins.filter(|c| !super::asks_above(s, When::Discard, c.2)) {
            self.coins = None;
            let want = had + super::coins_due(before, due + second_coins(before, s));
            let has = s.turn.coins;
            return (turn == s.turn.number && has != want)
                .then(|| format!("{has} coins after the windows of a discard, {want} by its count"));
        }
        let counts =
            matches!((d.kind.asker, d.kind.step), (Asker::Card(id::VAULT), 0) | (Asker::Card(id::STOREROOM), 1));
        if super::opened(before, s, When::Discard) && counts && d.subject == p {
            let count = log.iter().find_map(|e| match *e {
                Entry::Moved { player, verb: Verb::DiscardTogether, count, .. } if player == p => Some(count),
                _ => None,
            });
            let outer = super::outer_windows(before, s, When::Discard);
            self.coins = count.map(|n| (before.turn.number, (before.turn.coins, n), outer));
        }
        None
    }

    fn take(&mut self, p: Player, c: CardId) -> Option<(CardId, bool)> {
        let gained = &mut self.gained[p.index()];
        gained.iter().position(|g| g.0 == c).map(|i| gained.swap_remove(i))
    }

    fn read(&mut self, before: &State, s: &State, p: Player, log: &[Entry]) {
        // The cards a possessed player trashed come back to their discard pile as that turn ends,
        // which is no discard. They are those no longer set aside, and in a step that returns them
        // they are the first Tunnels its log discards: a discard before them would have asked first.
        let mut back = match before.slot_of(id::TUNNEL) {
            Some(k) if before.turn.kind == TurnKind::Possessed && p == before.turn.player => {
                let aside = |s: &State| usize::from(s.count(Loc::PossessedTrash(p), k));
                (aside(before) + trashed_tunnels(log, p)).saturating_sub(aside(s))
            }
            _ => 0,
        };
        for e in log {
            let Entry::Moved { player, verb, cards, top, .. } = e else { continue };
            if *player != p {
                continue;
            }
            match verb {
                Verb::Gain | Verb::GainFromTrash => {
                    self.counts.dens += cards.iter().filter(|&&c| c == id::DEN_OF_SIN).count() as u64;
                    self.gained[p.index()].extend(cards.iter().map(|&c| (c, top.is_some())));
                }
                Verb::Shuffle => {
                    self.unasked[p.index()] = 0;
                    self.gained[p.index()].retain(|&(_, piled)| !piled);
                }
                Verb::Discard | Verb::DiscardFromDeck | Verb::DiscardTogether | Verb::DiscardAside => {
                    let discarded = cards.iter().filter(|&&c| c == id::TUNNEL).count();
                    let returned = if *verb == Verb::Discard { discarded.min(back) } else { 0 };
                    back -= returned;
                    self.unasked[p.index()] += (discarded - returned) as i64;
                }
                _ => {}
            }
        }
    }
}

/// The coins a card around the discard gives as it follows its instructions again (Reckless) in the
/// step from `before` to `s`, before it asks anything (`docs/rules/cards/plunder.md`).
fn second_coins(before: &State, s: &State) -> u16 {
    let to_follow = |s: &State, c: CardId| {
        let times = |f: &Frame| match *f {
            Frame::Engine(EngineFrame::Playing { me, follow, .. }) if s.id(me.card()) == c => u16::from(follow),
            _ => 0,
        };
        s.stack.as_slice().iter().map(times).sum::<u16>()
    };
    let gives = [(id::SHOP, 1), (id::COURIER, 1), (id::VASSAL, 2)];
    gives.iter().map(|&(c, n)| n * to_follow(before, c).saturating_sub(to_follow(s, c))).sum()
}

/// The Tunnels of `p` the log trashes.
fn trashed_tunnels(log: &[Entry], p: Player) -> usize {
    let trashed = |e: &Entry| match e {
        Entry::Moved { player, verb, cards, .. }
            if *player == p
                && matches!(verb, Verb::Trash | Verb::TrashFromDeck | Verb::TrashTogether | Verb::TrashThis) =>
        {
            cards.iter().filter(|&&c| c == id::TUNNEL).count()
        }
        _ => 0,
    };
    log.iter().map(trashed).sum()
}

/// Whether the entry puts cards of `p` from another place than the Supply onto the discard pile.
fn discards(e: &Entry, p: Player) -> bool {
    matches!(e, Entry::Moved { player, verb, .. } if *player == p
        && matches!(verb, Verb::Discard | Verb::DiscardFromDeck | Verb::DiscardTogether | Verb::DiscardAside
            | Verb::DeckToDiscard | Verb::Cleanup | Verb::LeavePlay))
}
