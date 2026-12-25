//! The self-check's record of the Allies: what a payment of Favors bought, read from the choices, what
//! each question offers and the public log, never from the engine's windows or the cards' own frames.
//! One thing is read from the stack: how many cards a player looks at lie apart from the deck
//! (`apart`). How many Favors each player holds is counted beside the other tokens (`tokens.rs`).
//!
//! - The Ally is offered to the player whose moment it is, once for each: Circle of Witches while a
//!   play of a Liaison by that player is left that no answer closed (a Royal Carriage replays the
//!   Liaison before the first play's answer), Trappers' Lodge once the player gained a card in the
//!   turn, the other two to the turn's player, once.
//! - Each is offered at its moment to a player who can pay (`not_offered`): Cave Dwellers before the
//!   Action phase, Circle of Witches after a Liaison played from the hand, Trappers' Lodge at a gain
//!   in any player's turn, Coastal Haven before a turn of any kind ends with cards in the hand.
//! - An Ally that hears each play opens windows of its own, which ask nothing about the Tavern mat: a
//!   Royal Carriage or a Coin of the Realm is offered once after each Action, and the play a Royal
//!   Carriage makes again brings no second offer.
//! - Cave Dwellers: each Favor discards the card named and draws one card, once.
//! - Circle of Witches: a Liaison played from the Action phase by a player with three Favors offers
//!   it; taken up, the other player gains one Curse while there is one.
//! - Trappers' Lodge: one card its player gained this turn moves onto the deck, unless it lies there.
//! - Coastal Haven: the cards named are in the next hand, beside the cards drawn for it.

use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Player, Types};
use crate::state::State;
use crate::turn::{EngineFrame, Phase};
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// Games with an Ally, and what was seen in them. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Favors {
    pub games: u64,
    /// Favors paid to Cave Dwellers, plays of a Liaison Circle of Witches took up, cards Trappers'
    /// Lodge moved and cards Coastal Haven kept.
    pub caves: u64,
    pub circles: u64,
    pub lodges: u64,
    pub kept: u64,
    /// Of the circles, those that found no Curse left; of the lodges, those out of the player's turn.
    pub no_curse: u64,
    pub out_of_turn: u64,
}

impl Favors {
    pub(super) fn absorb(&mut self, later: &Favors) {
        let Favors { games, caves, circles, lodges, kept, no_curse, out_of_turn } = *later;
        self.games += games;
        self.caves += caves;
        self.circles += circles;
        self.lodges += lodges;
        self.kept += kept;
        self.no_curse += no_curse;
        self.out_of_turn += out_of_turn;
    }
}

/// The Favors the answer `c` pays: the window's answer that names an Ally of a fixed price, the
/// repeat of Cave Dwellers, and each card Coastal Haven keeps.
pub(super) fn paid(d: Decision, c: Choice) -> u8 {
    match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(_), 1, Choice::Card(id::CAVE_DWELLERS | id::TRAPPERS_LODGE)) => 1,
        (Asker::Turn(_), 1, Choice::Card(id::CIRCLE_OF_WITCHES)) => 3,
        (Asker::Card(id::CAVE_DWELLERS), 1, Choice::Mode(0)) => 1,
        (Asker::Card(id::COASTAL_HAVEN), 0, Choice::Card(_)) => 1,
        _ => 0,
    }
}

#[derive(Clone, Debug)]
pub(super) struct FavorRecord {
    pub(super) counts: Favors,
    ally: CardId,
    /// The cards each player gained in the turn.
    gained: [Vec<CardId>; Player::COUNT],
    /// The cards Coastal Haven keeps for the next hand of the player whose Clean-up it is.
    kept: Vec<CardId>,
    /// The choice of an Inn's Actions ended in the step, which shuffles the deck.
    shuffled: bool,
    /// The plays of a Liaison by each player since the last decision of a phase, less those at which
    /// Circle of Witches was offered and the player took it or closed the window.
    unanswered: [i64; Player::COUNT],
    /// The Actions each player played since the last decision of a phase, those a Royal Carriage made
    /// again apart, less the windows closed that offered a card of `AFTER_AN_ACTION`.
    uncalled: [i64; Player::COUNT],
    /// The Ally was offered in the turn.
    shown: bool,
}

/// The cards on the Tavern mat called right after an Action.
const AFTER_AN_ACTION: [CardId; 2] = [id::ROYAL_CARRIAGE, id::COIN_OF_THE_REALM];

fn gain_of(e: &Entry) -> Option<(Player, CardId)> {
    match e {
        Entry::Moved { player, verb: Verb::Gain | Verb::GainFromTrash, cards, .. } => {
            cards.first().map(|&c| (*player, c))
        }
        _ => None,
    }
}

/// The cards `p` looks at, apart from the deck.
fn apart(s: &State, p: Player) -> u8 {
    let looked = |f: &Frame| match *f {
        Frame::Engine(EngineFrame::Looked { player, n }) if player == p => n,
        _ => 0,
    };
    s.stack.as_slice().iter().map(looked).max().unwrap_or(0)
}

fn moves_of(e: &Entry, p: Player) -> bool {
    matches!(e, Entry::Moved { player, .. } if *player == p)
}

/// Of `p`: how many entries of `verb` move one card.
fn ones(log: &[Entry], p: Player, of: Verb) -> usize {
    let one = |e: &&Entry| matches!(e, Entry::Moved { player, verb, count: 1, .. } if *player == p && *verb == of);
    log.iter().filter(one).count()
}

/// Whether a window asks in `s` and offers `c`.
fn offered(s: &State, c: CardId) -> bool {
    let window = |d: Decision| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 1));
    s.decision().is_some_and(window) && s.legal().contains(Choice::Card(c))
}

impl FavorRecord {
    pub(super) fn of(s: &State) -> Option<FavorRecord> {
        let ally = s.landscapes.ids.as_slice().iter().find(|&&c| info(c).types.has(Types::ALLY));
        ally.map(|&ally| FavorRecord {
            counts: Favors { games: 1, ..Favors::default() },
            ally,
            gained: Default::default(),
            kept: Vec::new(),
            shuffled: false,
            unanswered: [0; Player::COUNT],
            uncalled: [0; Player::COUNT],
            shown: offered(s, ally),
        })
    }

    /// One answer, the agent's or the run loop's.
    pub(super) fn see(&mut self, d: Decision, c: Choice) {
        let n = u64::from(paid(d, c));
        self.shuffled |= (d.kind.asker, c) == (Asker::Card(id::INN), Choice::Stop);
        match (d.kind.asker, c) {
            (Asker::Card(id::COASTAL_HAVEN), Choice::Card(card)) => {
                self.kept.push(card);
                self.counts.kept += n;
            }
            _ if n == 0 => {}
            _ => match self.ally {
                id::CAVE_DWELLERS => self.counts.caves += n,
                id::CIRCLE_OF_WITCHES => self.counts.circles += 1,
                _ => self.counts.lodges += 1,
            },
        }
    }

    /// The cards the next hand has beside those drawn for it.
    pub(super) fn kept(&self) -> u16 {
        self.kept.len() as u16
    }

    /// The first difference after the step in which `c` answered `d` and led from `before` to `s`,
    /// with P0's `log` of it, of which `own` entries came before the turn that began in it.
    pub(super) fn differs(
        &mut self,
        (before, s): (&State, &State),
        d: Decision,
        c: Choice,
        log: &[Entry],
        own: usize,
    ) -> Option<String> {
        let of = |c: CardId, t| i64::from(before.slot_of(c).is_some_and(|k| before.types_of(k).has(t)));
        for e in log {
            match *e {
                Entry::Played { player, card, .. } => {
                    self.unanswered[player.index()] += of(card, Types::LIAISON);
                    self.uncalled[player.index()] += of(card, Types::ACTION);
                }
                _ => {}
            }
        }
        let answers = c == Choice::Stop || c == Choice::Card(self.ally);
        self.unanswered[d.subject.index()] -= i64::from(answers && self.offers(before));
        let closes = c == Choice::Stop || c == Choice::Card(id::ROYAL_CARRIAGE);
        self.uncalled[d.subject.index()] -= i64::from(closes && AFTER_AN_ACTION.iter().any(|&c| offered(before, c)));
        let wrong = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 1, Choice::Card(card)) if card == self.ally => {
                self.offered_twice(before, s, d).or_else(|| self.bought(before, s, d.subject, log))
            }
            (Asker::Card(id::CAVE_DWELLERS), 0, Choice::Card(card)) => cave(before, s, d.subject, card, log),
            _ => None,
        };
        let wrong = wrong.or_else(|| self.not_offered(before, s, d, c, log));
        self.shown = self.offers(s) || self.shown && s.turn.number == before.turn.number;
        if s.turn.number != before.turn.number {
            self.gained = Default::default();
        }
        for (p, card) in log.iter().filter_map(gain_of) {
            self.gained[p.index()].push(card);
        }
        let wrong = wrong.or_else(|| self.not_kept(before, s, log, own)).or_else(|| self.not_due(s));
        self.shuffled = false;
        if s.decision().is_none_or(|d| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 0))) {
            (self.unanswered, self.uncalled) = Default::default();
        }
        if s.turn.number != before.turn.number || s.result.is_some() {
            self.kept.clear();
        }
        wrong
    }

    fn offers(&self, s: &State) -> bool {
        offered(s, self.ally)
    }

    /// The Ally offered to a player who has no moment of it.
    fn not_due(&self, s: &State) -> Option<String> {
        let p = s.decision()?.subject;
        let called = AFTER_AN_ACTION.into_iter().find(|&c| offered(s, c));
        if let Some(c) = called.filter(|_| self.uncalled[p.index()] <= 0) {
            return Some(format!("{p:?} is offered {} with no Action left to call it after", c.name()));
        }
        let due = match self.ally {
            id::CIRCLE_OF_WITCHES => self.unanswered[p.index()] > 0,
            id::TRAPPERS_LODGE => !self.gained[p.index()].is_empty(),
            _ => s.turn.player == p,
        };
        (!due && self.offers(s)).then(|| format!("{p:?} is offered {} with nothing to take it up at", self.ally.name()))
    }

    /// The Ally of a turn's start or of Clean-up offered again in the same turn. Each play of a
    /// Liaison is counted apart, and of cards gained together each has a window of its own.
    fn offered_twice(&self, before: &State, s: &State, d: Decision) -> Option<String> {
        let once = !matches!(self.ally, id::CIRCLE_OF_WITCHES | id::TRAPPERS_LODGE);
        let again = once && s.turn.number == before.turn.number && self.offers(s);
        again.then(|| format!("{:?} took up {} and is offered it again", d.subject, self.ally.name()))
    }

    fn bought(&mut self, before: &State, s: &State, p: Player, log: &[Entry]) -> Option<String> {
        match self.ally {
            id::CIRCLE_OF_WITCHES => {
                let curse = Some((p.other(), id::CURSE));
                let left = before.slot_of(id::CURSE).map_or(0, |k| before.count(Loc::Supply, k));
                self.counts.no_curse += u64::from(left == 0);
                let first = log.first().and_then(gain_of) == curse;
                let second = log.get(1).and_then(gain_of) == curse;
                (first != (left > 0) || second)
                    .then(|| format!("{:?} was to gain one Curse, with {left} left: {log:?}", p.other()))
            }
            id::TRAPPERS_LODGE => {
                self.counts.out_of_turn += u64::from(before.turn.player != p);
                let taken = |e: Option<&Entry>| match e {
                    Some(Entry::Moved { player, verb: Verb::TakeMoved, cards, .. }) if *player == p => {
                        cards.first().copied()
                    }
                    _ => None,
                };
                let gained = &self.gained[p.index()];
                // Cards looked at lie apart, and go back on top of it once their effect is over (W10
                // of `docs/rules/turn-structure.md`).
                let on_top = |s: &State, c: CardId| {
                    (0..=apart(before, p)).any(|n| s.known_top(p, n).map(|k| s.id(k)) == Some(c))
                };
                let held = |s: &State, c: CardId| s.slot_of(c).map_or(0, |k| s.count(Loc::Deck(p), k));
                // A Villa that lay there already goes to the hand by its own ability after it.
                let villa = |c: CardId| c == id::VILLA && on_top(before, c) && held(s, c) + 1 == held(before, c);
                let right = match taken(log.first()) {
                    Some(c) if villa(c) => gained.contains(&c) && taken(log.get(1)).is_none(),
                    // With another act of the player in the step the deck may have changed since. An
                    // Inn, gained, looks at the discard pile and then shuffles the deck: it is in it still.
                    Some(c) => {
                        let inn = |e: &Entry| {
                            matches!(e, Entry::Moved { verb: Verb::LookDiscard | Verb::ShuffleAsideIntoDeck, .. })
                        };
                        let moved_since = log[1..].iter().any(|e| moves_of(e, p) && !inn(e));
                        let lies = if self.shuffled { held(s, c) == held(before, c) + 1 } else { on_top(s, c) };
                        gained.contains(&c) && taken(log.get(1)).is_none() && (moved_since || lies)
                    }
                    // Gained onto the deck, it lies there already.
                    None => gained.iter().any(|&c| on_top(before, c)),
                };
                (!right).then(|| format!("{p:?} was to put one of {gained:?} onto the deck: {log:?}"))
            }
            _ => None,
        }
    }

    /// A player who could pay and whose moment of the Ally passed without the offer.
    fn not_offered(&self, before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
        let phase_asks = |d: Decision| matches!((d.kind.asker, d.kind.step), (Asker::Turn(_), 0));
        let same_turn = s.turn.number == before.turn.number;
        // Between two questions of a phase every window of what happened has closed.
        let closed = same_turn && s.decision().is_some_and(phase_asks);
        let missed = match self.ally {
            id::CAVE_DWELLERS => {
                let began = !same_turn || before.turn.phase == Phase::Start;
                let p = s.turn.player;
                let shown = self.offers(s) || same_turn && self.shown;
                (began && s.result.is_none() && s.turn.phase != Phase::Start && !shown && s.favors(p) > 0).then_some(p)
            }
            // Played from the hand, with no Way that could replace what it does.
            id::CIRCLE_OF_WITCHES => {
                let liaison = matches!((d.kind.asker, d.kind.step, c),
                    (Asker::Turn(Phase::Action), 0, Choice::Card(card)) if info(card).types.has(Types::LIAISON));
                (liaison && closed && s.favors(d.subject) >= 3).then_some(d.subject)
            }
            // The gain is all that happened to the player's cards, so the card lies where it came.
            id::TRAPPERS_LODGE => [Player::P0, Player::P1].into_iter().find(|&p| {
                let mut moves = log.iter().filter(|e| moves_of(e, p));
                let gained = moves.next().and_then(gain_of).is_some() && moves.next().is_none();
                closed && gained && before.favors(p) > 0 && s.favors(p) > 0
            }),
            // From the last question of a phase on, no card leaves the hand before Clean-up.
            id::COASTAL_HAVEN => {
                let p = before.turn.player;
                let ended = !same_turn || s.result.is_some();
                let could = before.favors(p) > 0 && before.size(Loc::Hand(p)) > 0;
                (ended && phase_asks(d) && c == Choice::Stop && !self.shown && could).then_some(p)
            }
            _ => None,
        };
        missed.map(|p| format!("{p:?} could pay for {} and was not offered it", self.ally.name()))
    }

    /// The cards Coastal Haven kept are among the next hand, when nothing but its draw touched it.
    fn not_kept(&self, before: &State, s: &State, log: &[Entry], own: usize) -> Option<String> {
        let p = before.turn.player;
        let next = s.turn.number.wrapping_sub(before.turn.number) == 1;
        if self.kept.is_empty() || !next || log[own..].iter().any(|e| moves_of(e, p)) {
            return None;
        }
        let copies = |c: CardId| self.kept.iter().filter(|&&k| k == c).count();
        let held = |c: CardId| s.slot_of(c).map_or(0, |k| s.count(Loc::Hand(p), k));
        let gone = self.kept.iter().find(|&&c| usize::from(held(c)) < copies(c));
        gone.map(|c| format!("{p:?} kept a {} that is not in the next hand", c.name()))
    }
}

/// One card discarded and one drawn. A Tunnel asks between the two, and the -1 Card token takes the
/// draw.
fn cave(before: &State, s: &State, p: Player, card: CardId, log: &[Entry]) -> Option<String> {
    let named = matches!(log.first(), Some(Entry::Moved { player, verb: Verb::Discard, cards, .. })
        if *player == p && cards[..] == [card]);
    if !named {
        return Some(format!("{p:?} was to discard {}: {log:?}", card.name()));
    }
    if card == id::TUNNEL || before.has_minus_card(p) {
        return None;
    }
    let (discards, draws) = (ones(log, p, Verb::Discard), ones(log, p, Verb::Draw));
    // Asked for another Favor, the player has done nothing else.
    let only = s.decision().is_some_and(|d| (d.kind.asker, d.kind.step) == (Asker::Card(id::CAVE_DWELLERS), 1));
    let right = if only { (discards, draws) == (1, 1) } else { draws >= 1 };
    (!right).then(|| format!("{p:?} was to draw one card for {}: {log:?}", card.name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Steps;
    use crate::selfcheck::kit::{card, Game, P0, P1};
    use crate::selfcheck::Watched;
    use crate::setup::Kingdom;
    use crate::state::Rules;
    use crate::view::Journal;

    type Spoil = fn(&mut Game, &mut Vec<Entry>);

    /// What the record says of the choices `picks` from `g`, when `spoil` changes what the last of
    /// them leaves: the state, or the log the record is shown.
    fn says(mut g: Game, picks: &[Choice], spoil: Spoil) -> String {
        let mut r = FavorRecord::of(&g.s).expect("a game with an Ally");
        for (i, &c) in picks.iter().enumerate() {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            r.see(d, c);
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            let mut steps = Steps::measuring();
            g.s.step_with(c, &mut watched, &mut steps).expect("legal");
            g.rng = watched.inner;
            steps.take_auto().iter().for_each(|a| r.see(a.decision, a.choice));
            let mut log = watched.journal.in_order_seen_by(P0);
            let began = g.s.turn.number != before.turn.number;
            let next = if began { watched.journal.latest_turn_seen_by(P0).len() } else { 0 };
            let own = log.len() - next;
            if i + 1 == picks.len() {
                spoil(&mut g, &mut log);
            }
            if let Some(wrong) = r.differs((&before, &g.s), d, c, &log, own.min(log.len())) {
                return wrong;
            }
        }
        String::new()
    }

    /// `picks` are right by the record, and wrong with each of `spoils`, for the reason it names.
    fn finds(name: &str, g: Game, picks: &[Choice], spoils: &[(&str, Spoil)]) {
        assert_eq!(says(g, picks, |_, _| {}), "", "{name}");
        for (i, &(why, spoil)) in spoils.iter().enumerate() {
            let said = says(g, picks, spoil);
            assert!(said.contains(why), "{name}, wrong {i}: {said:?} without {why:?}");
        }
    }

    fn game(ally: &str) -> Game {
        let k = Kingdom::from_names(&["Underling", "Village"], &[ally]).expect("cards the loop runs");
        Game::of(k, Rules::default(), 43)
    }

    fn of_verb(e: &Entry, of: Verb) -> bool {
        matches!(e, Entry::Moved { verb, .. } if *verb == of)
    }

    fn doubled(log: &mut Vec<Entry>, of: Verb) {
        let i = log.iter().position(|e| of_verb(e, of)).expect("it happened");
        log.insert(i, log[i].clone());
    }

    /// Each effect left out, and done twice.
    #[test]
    fn the_favor_record_reports_an_effect_that_does_not_happen_and_one_that_happens_twice() {
        let mut g = game("Cave Dwellers");
        g.set_favors(P1, 2);
        g.arrange(P1, &[id::ESTATE, id::COPPER], &[id::GOLD; 8], &[], &[]);
        g.next_turn();
        finds(
            "Cave Dwellers",
            g,
            &[card(id::CAVE_DWELLERS), card(id::ESTATE)],
            &[
                ("was to draw one card", |_, log| log.retain(|e| !of_verb(e, Verb::Draw))),
                ("was to draw one card", |_, log| doubled(log, Verb::Draw)),
                ("was to draw one card", |_, log| doubled(log, Verb::Discard)),
                ("was to discard", |_, log| log.retain(|e| !of_verb(e, Verb::Discard))),
            ],
        );

        let mut g = game("Circle of Witches");
        g.set_favors(P0, 5);
        g.arrange(P0, &[id::UNDERLING, id::UNDERLING], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        finds(
            "Circle of Witches",
            g,
            &[card(id::UNDERLING), card(id::CIRCLE_OF_WITCHES)],
            &[
                ("was to gain one Curse", |_, log| log.clear()),
                ("was to gain one Curse", |_, log| doubled(log, Verb::Gain)),
            ],
        );
        finds(
            "a Liaison",
            g,
            &[card(id::UNDERLING)],
            &[
                ("was not offered it", |g, _| g.step(Choice::Stop)),
                ("with nothing to take it up at", |_, log| log.clear()),
            ],
        );

        // With one Royal Carriage called, the other is offered after the Underling alone, and not
        // after the play the first makes again.
        let k = Kingdom::from_names(&["Underling", "Royal Carriage"], &["Circle of Witches"]).expect("runs");
        let mut g = Game::of(k, Rules::default(), 43);
        g.set_favors(P0, 0);
        (0..2).for_each(|_| g.to_mat(P0, id::ROYAL_CARRIAGE));
        g.arrange(P0, &[id::UNDERLING, id::UNDERLING], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        finds(
            "a Royal Carriage",
            g,
            &[card(id::UNDERLING), card(id::ROYAL_CARRIAGE)],
            &[("with no Action left", |_, log| log.clear())],
        );

        let mut g = game("Trappers' Lodge");
        g.buy_phase(P0, &[id::GOLD]);
        g.set_buys(2);
        finds(
            "Trappers' Lodge",
            g,
            &[card(id::SILVER), card(id::TRAPPERS_LODGE)],
            &[
                ("onto the deck", |g, _| g.onto_deck(P0, id::COPPER)),
                ("onto the deck", |_, log| log.clear()),
                ("onto the deck", |_, log| doubled(log, Verb::TakeMoved)),
            ],
        );

        // An Inn put onto the deck lies on it while its own question is open, and is somewhere in the
        // deck once that has shuffled it.
        let bought = |discard: &[CardId]| {
            let k = Kingdom::from_names(&["Underling", "Inn", "Village"], &["Trappers' Lodge"]).expect("runs");
            let mut g = Game::of(k, Rules::default(), 43);
            g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            g.set_buys(2);
            g.arrange(P0, &[], &[id::COPPER; 5], &[], discard);
            g
        };
        let picks = [card(id::INN), card(id::TRAPPERS_LODGE)];
        finds(
            "an Inn that asks",
            bought(&[id::VILLAGE]),
            &picks,
            &[("onto the deck", |g, _| g.onto_deck(P0, id::COPPER))],
        );
        finds(
            "an Inn that shuffles",
            bought(&[id::COPPER]),
            &picks,
            &[
                ("onto the deck", |g, _| g.arrange(P0, &[], &[id::COPPER; 6], &[], &[id::INN])),
                ("onto the deck", |g, _| g.onto_deck(P0, id::INN)),
            ],
        );

        let mut g = game("Coastal Haven");
        g.set_favors(P0, 2);
        g.arrange(P0, &[id::GOLD, id::DUCHY, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        finds(
            "Coastal Haven",
            g,
            &[Choice::Stop, card(id::COASTAL_HAVEN), card(id::GOLD), card(id::DUCHY)],
            &[("is not in the next hand", |g, _| g.arrange(P0, &[id::GOLD; 7], &[], &[], &[]))],
        );
    }

    /// Each Ally at its moment, for a player who can pay: closing the window behind the record's back
    /// is an offer that never came.
    #[test]
    fn the_favor_record_reports_an_ally_that_is_not_offered() {
        const NEVER: &[(&str, Spoil)] = &[("was not offered it", |g, _| g.step(Choice::Stop))];
        let with = |ally: &str, pile: &str| {
            Game::of(Kingdom::from_names(&["Underling", pile], &[ally]).expect("runs"), Rules::default(), 43)
        };

        let mut g = game("Cave Dwellers");
        g.until(P0, Phase::Buy);
        finds("the start of a turn", g, &[Choice::Stop], NEVER);

        let mut g = game("Trappers' Lodge");
        g.buy_phase(P0, &[id::GOLD]);
        g.set_buys(2);
        finds("a purchase", g, &[card(id::SILVER)], NEVER);

        let mut g = with("Trappers' Lodge", "Witch");
        g.arrange(P0, &[id::WITCH], &[id::COPPER; 8], &[], &[]);
        g.set_favors(P0, 0);
        g.action_phase();
        finds("a gain in the other player's turn", g, &[card(id::WITCH)], NEVER);

        let mut g = with("Coastal Haven", "Outpost");
        g.arrange(P0, &[id::OUTPOST, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.until(P0, Phase::Buy);
        finds("the end of a turn", g, &[Choice::Stop], NEVER);
        (0..2).for_each(|_| g.step(Choice::Stop));
        g.until(P0, Phase::Buy);
        assert_eq!(g.turn().1, crate::selfcheck::TurnKind::Outpost);
        finds("the end of an Outpost turn", g, &[Choice::Stop], NEVER);
    }
}
