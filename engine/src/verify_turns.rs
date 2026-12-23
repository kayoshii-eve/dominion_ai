//! The turn sequence with extra turns, checked on the real engine for every order of plays in a
//! stated scope (`docs/design/formal-verification.md`; the skill `verify-turn-sequence`).
//!
//! Explicit-state exploration. A node is a real `State` at the first decision a turn returns.
//! An action plays one turn there with real card plays and runs `State::step` until a later
//! turn returns a decision or the game is over. Nodes whose `Key` is equal are merged, and the
//! exploration runs until no new key appears. Each key keeps up to `witnesses` concrete states
//! reached by different paths, chosen to differ in `shade`, and every action runs from each of
//! them: their outcomes must be equal. Before each turn, `Run::prep` arranges the state (hands,
//! decks, discard piles, Actions, the Supply). So a pass holds for plays of any length within
//! the scope only for code that reads nothing outside the key and the parts `shade` varies; the
//! turn number, natural hands, decks and discard piles, the Supply, other tokens and the
//! possessed player's set-aside cards are never varied. The oracle over natural games
//! (`natural`) reaches those, along the games it plays.
//!
//! `Spec` is the documents' turn sequence (`docs/rules/turn-structure.md` 1.2, 1.3, 11.2),
//! written from the documents and not from `ExtraTurns`. The checks compare the engine with it
//! and with the properties stated in `PROPERTIES`.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

use crate::chance::{Chance, DrawEvent, DrawKind, DrawPick, FateDeck, Rng};
use crate::decision::{Asker, Choice, Decision};
use crate::frame::{Frame, Paused, Steps};
use crate::ids::{id, info, CardId, Player, Slot, Types};
use crate::setup::Kingdom;
use crate::state::{Life, Rules, State};
use crate::turn::{ActionPhase, EngineFrame, GainTo, Phase, TurnKind, When};
use crate::zones::{Loc, Move};

#[path = "verify_natural.rs"]
mod natural;

const N: u8 = 0;
const O: u8 = 1;
const P: u8 = 2;

/// A turn: its player and its kind (`N`, `O` or `P`).
type T = (u8, u8);

fn code(k: TurnKind) -> u8 {
    match k {
        TurnKind::Normal => N,
        TurnKind::Outpost => O,
        TurnKind::Possessed => P,
    }
}

fn turn_of(s: &State) -> T {
    (s.turn.player.0, code(s.turn.kind))
}

fn words(t: T) -> String {
    let kind = ["normal turn", "Outpost turn", "possessed turn (P_ decides)"][t.1 as usize];
    format!("P{}'s {}", t.0, kind.replace('_', &(1 - t.0).to_string()))
}

const KINGDOM: [&str; 5] = ["Outpost", "Possession", "Caravan", "Throne Room", "Village"];

const PROPERTIES: [&str; 8] = [
    "P1 the queue never passes its capacity and holds the turns the documents leave waiting",
    "P2 no possessed turn is its player's second extra turn in a row, no Outpost turn a third turn",
    "P3 the next turn is one the documents' rule names",
    "P4 Outpost gives a three-card hand; the possessor decides the possessed turn",
    "P5 what stays in play after each Clean-up is what the documents say",
    "P6 every step returns a decision or the end, starting at most two turns",
    "P7 the game is over once the turn that met its end condition is over, and no turn follows",
    "P8 the tie rule counts normal turns only",
];

/// For each property, the open questions (`docs/rules/open-questions.md`) whose reading in `Spec`
/// its statement rests on. Every failure prints them, so that a reading changed on purpose is
/// told from a fault of the engine.
const READINGS: [&str; 8] = [
    "Q-0011 (Spec::next), Q-0017 and Q-0018 (Spec::allowed)",
    "Q-0017 and Q-0018 (Spec::allowed)",
    "Q-0011 (Spec::next), Q-0017 and Q-0018 (Spec::allowed)",
    "no open question",
    "Q-0016 and Q-0026 (Spec::in_play_after)",
    "no open question",
    "no open question",
    "no open question",
];

/// What one turn plays, in this order: the Outpost part, the Possession part, the Caravan part.
/// `outpost` and `possession`: 0, 1 or 2 cards, or 3 for Throne Room on one. `caravan`: 0, 1,
/// 2 for Throne Room on one, 3 for Throne Room on Throne Room on two Caravans (the inner Throne
/// Room plays each Caravan twice).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Plays {
    outpost: u8,
    possession: u8,
    caravan: u8,
}

impl Plays {
    const NOTHING: Plays = Plays { outpost: 0, possession: 0, caravan: 0 };

    fn outposts(self) -> u8 {
        [0, 1, 2, 2][self.outpost as usize]
    }

    fn possessions(self) -> u8 {
        [0, 1, 2, 2][self.possession as usize]
    }

    /// Plays of Caravan: the cards it draws when played, and again at its owner's next turn.
    fn caravan_plays(self) -> u8 {
        [0, 1, 2, 4][self.caravan as usize]
    }

    fn caravans(self) -> u8 {
        [0, 1, 1, 2][self.caravan as usize]
    }

    fn played(self) -> Played {
        let mut thrones = Vec::new();
        if self.outpost == 3 {
            thrones.push(Throne { first_outpost: true, caravan: false });
        }
        if self.possession == 3 {
            thrones.push(Throne::default());
        }
        match self.caravan {
            2 => thrones.push(Throne { first_outpost: false, caravan: true }),
            3 => thrones.extend([Throne::default(), Throne { first_outpost: false, caravan: true }]),
            _ => {}
        }
        Played {
            outposts: self.outposts().into(),
            possessions: self.possessions().into(),
            caravans: self.caravans().into(),
            caravan_plays: self.caravan_plays().into(),
            thrones,
            carriages: Vec::new(),
        }
    }

    fn cards(self) -> Vec<CardId> {
        let mut c = Vec::new();
        let n = |k: u8| if k == 3 { 1 } else { k as usize };
        c.extend(std::iter::repeat_n(id::OUTPOST, n(self.outpost)));
        c.extend(std::iter::repeat_n(id::POSSESSION, n(self.possession)));
        c.extend(std::iter::repeat_n(id::CARAVAN, self.caravans() as usize));
        let thrones =
            usize::from(self.outpost == 3) + usize::from(self.possession == 3) + [0, 0, 1, 2][self.caravan as usize];
        c.extend(std::iter::repeat_n(id::THRONE_ROOM, thrones));
        c
    }

    fn all(caravans: &[u8]) -> Vec<Plays> {
        let mut v = Vec::new();
        for outpost in 0..4 {
            for possession in 0..4 {
                for &caravan in caravans {
                    v.push(Plays { outpost, possession, caravan });
                }
            }
        }
        v
    }
}

impl fmt::Display for Plays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        let card = |k: u8, name: &str| match k {
            1 => Some(name.to_string()),
            2 => Some(format!("{name} twice")),
            3 => Some(format!("Throne Room on {name}")),
            _ => None,
        };
        parts.extend(card(self.outpost, "Outpost"));
        parts.extend(card(self.possession, "Possession"));
        parts.extend(match self.caravan {
            1 => Some("Caravan".to_string()),
            2 => Some("Throne Room on Caravan".to_string()),
            3 => Some("Throne Room on Throne Room on two Caravans".to_string()),
            _ => None,
        });
        if parts.is_empty() {
            write!(f, "nothing")
        } else {
            write!(f, "{}", parts.join(", "))
        }
    }
}

/// One transition: the plays of the turn at the node; whether the hands drawn for the next
/// turn hold a Village, so that the next turn returns its Action decision (only with
/// `auto_single`, where a hand of no Action and no Treasure makes a turn of forced choices);
/// whether the turn empties the Province pile.
#[derive(Clone, Copy, Debug)]
struct Action {
    plays: Plays,
    village: bool,
    end: bool,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "plays {}", self.plays)?;
        if self.end {
            write!(f, " and the Province pile runs out")?;
        }
        if self.village {
            write!(f, " (the next hands hold a Village)")?;
        }
        Ok(())
    }
}

/// What one turn played, as the documents' rule reads it. Built from `Plays` by the exploration
/// and from the decisions of a game by the natural-games oracle (`natural`).
#[derive(Clone, Default, Debug)]
struct Played {
    outposts: u16,
    possessions: u16,
    /// Caravan cards played, and the plays of them (each play draws a card at the next turn).
    caravans: u16,
    caravan_plays: u16,
    /// Every Throne Room played, in the order played.
    thrones: Vec<Throne>,
    /// Every Royal Carriage called, in the order called.
    carriages: Vec<Carriage>,
}

/// What a called Royal Carriage replayed, as far as staying goes: it stays in play exactly
/// while that card stays (adventures.md, Royal Carriage), one step down. A Carriage that
/// replayed a Throne Room is discarded even when the Throne Room stays for a Duration card it
/// played: the Throne Room is not the Duration card (Q-0026, the engine's reading).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Carriage {
    Caravan,
    FirstOutpost,
    Leaves,
}

/// What one Throne Room played directly that can stay in play. A Throne Room it played counts
/// for neither: that one has its own entry. One Throne Room cannot play the turn's first Outpost
/// twice over: each of its plays chooses a card from hand, and the first Outpost is in play once
/// chosen, so a second Outpost it chooses is another card, one that does not stay.
#[derive(Clone, Copy, Default, Debug)]
struct Throne {
    first_outpost: bool,
    caravan: bool,
}

/// The documents' turn sequence, the one statement of it that the exploration and the
/// natural-games oracle both compare the engine with: a changed reading is changed in `Spec`
/// alone (the skill's "Reading a failure" lists what each open question's other reading edits).
/// `now` is the turn in progress, `prev_mine` whether the turn before it was the same player's,
/// `waiting` the extra turns reserved and neither taken nor lapsed, in the order reserved,
/// `last_normal` the player of the last normal turn.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Spec {
    now: T,
    prev_mine: bool,
    waiting: Vec<T>,
    last_normal: u8,
}

/// `T`s sorted, to compare a queue with the documents' waiting turns whatever their order: the
/// order is the rule's to choose (`Spec::next`), not the comparison's.
fn sorted(q: &[T]) -> Vec<T> {
    let mut q = q.to_vec();
    q.sort();
    q
}

impl Spec {
    /// P0's turn 1.
    fn start() -> Spec {
        Spec { now: (0, N), prev_mine: false, waiting: Vec::new(), last_normal: 0 }
    }

    /// Turn-structure 1.2: an Outpost turn is not taken as its player's third turn in a row,
    /// a possessed turn not as its player's second extra turn in a row; a row is counted in the
    /// order turns are taken (Q-0017, option A; option B, a row in the player's own turns, needs a
    /// record of each player's last turn: a field, kept in `start` and `then`, read here). A
    /// possessed turn is its possessed player's turn, so that player's Outpost turn right after it
    /// is a second turn in a row and is taken (Q-0018, option A).
    fn allowed(&self, t: T) -> bool {
        let mine = self.now.0 == t.0;
        match t.1 {
            O => !(mine && self.prev_mine),
            P => !(mine && self.now.1 != N),
            _ => true,
        }
    }

    /// Turn-structure 11.2: one Outpost turn for the player and one possessed turn for the other
    /// player, however many times each card was played. An Outpost played in a possessed turn
    /// gives the possessed player the Outpost turn (Q-0018, option A).
    fn reserve(&mut self, played: &Played) {
        if played.outposts > 0 {
            self.waiting.push((self.now.0, O));
        }
        if played.possessions > 0 {
            self.waiting.push((1 - self.now.0, P));
        }
    }

    /// Turn-structure 1.2 and 1.3: every turn that may come next, with the turns left waiting in
    /// the order reserved. The last turn's player's waiting turns go first, in any order that
    /// player chooses, then the other player's (Q-0011, the pages' rule; the user's answer, the
    /// whole queue in the order reserved, is `first` = the head of `pool` alone, and changes
    /// nothing else); a turn the limits refuse leaves; with none left, the player after the last
    /// normal turn's takes a normal turn.
    fn next(&self) -> BTreeSet<(T, Vec<T>)> {
        let mut out = BTreeSet::new();
        let mut open = vec![self.waiting.clone()];
        while let Some(pool) = open.pop() {
            let mine: Vec<T> = pool.iter().copied().filter(|t| t.0 == self.now.0).collect();
            let first = if mine.is_empty() { pool.clone() } else { mine };
            if first.is_empty() {
                out.insert(((1 - self.last_normal, N), Vec::new()));
            }
            for t in first {
                let mut rest = pool.clone();
                rest.remove(rest.iter().position(|&u| u == t).expect("in the pool"));
                if self.allowed(t) {
                    out.insert((t, rest));
                } else {
                    open.push(rest);
                }
            }
        }
        out
    }

    fn then(&self, t: T, rest: Vec<T>) -> Spec {
        Spec {
            now: t,
            prev_mine: t.0 == self.now.0,
            waiting: rest,
            last_normal: if t.1 == N { t.0 } else { self.last_normal },
        }
    }

    /// Who answers a decision about `subject` during the turn `now`: the possessor for the
    /// possessed player in a possessed turn, the subject otherwise (alchemy.md, Possession).
    fn actor(now: T, subject: u8) -> u8 {
        if now.1 == P && subject == now.0 {
            1 - subject
        } else {
            subject
        }
    }

    /// Turn-structure 10.4 and seaside.md: the next hand is three cards after a turn that played
    /// Outpost, five otherwise.
    fn hand(played: &Played) -> u8 {
        if played.outposts > 0 {
            3
        } else {
            5
        }
    }

    /// Dominion2nd p.4: each player draws a first hand of five at setup.
    const FIRST_HAND: u16 = 5;

    /// Turn-structure 10.4 with D1: the Clean-up draws `Spec::hand` cards, or every card deck and
    /// discard pile hold when they hold fewer. Cards a possessed turn set aside are not there
    /// yet: they come back after that Clean-up (turn-structure 11.1, alchemy.md Possession 11).
    /// `cards` counts the player's cards in hand, deck, discard pile and set aside once the
    /// Clean-up is over; `set_aside` the cards the turn set aside.
    fn drawn(played: &Played, cards: u16, set_aside: u16) -> u16 {
        u16::from(Spec::hand(played)).min(cards.saturating_sub(set_aside))
    }

    /// Seaside.md, Caravan: each play draws one card at the start of its owner's next turn, of
    /// whatever kind, whoever took the turns between. The owner is the player of the turn that
    /// played it, possessed or not.
    fn owed(played: &Played) -> u16 {
        played.caravan_plays
    }

    /// The hand at the first decision of a turn past its start-of-turn window: `held` when the
    /// turn began, and one card for each of the `owed` draws while deck and discard pile hold
    /// one (D1), less one card for each Ratcatcher called while the hand held one, `trashed`
    /// (adventures.md, Ratcatcher; the call trashes nothing from an empty hand). The calls and
    /// the draws come in any order the player picks; the count is the same. `cards` counts the
    /// hand, deck, discard pile and set-aside cards as they were when the turn began, which the
    /// draws do not change; set-aside cards are counted as back.
    fn start_hand(held: u16, owed: u16, trashed: u16, cards: u16) -> u16 {
        (held + owed).min(cards) - trashed
    }

    /// Turn-structure 2.3 and adventures.md: a choice of Ratcatcher in the start-of-turn window
    /// calls it, and the call trashes a card when the hand holds one.
    fn trashes(asker: Asker, step: u8, c: Choice) -> bool {
        asker == Asker::Turn(Phase::Start) && step == 1 && c == Choice::Card(id::RATCATCHER)
    }

    /// What stays in play after the Clean-up of `player`'s turn that played `played`, when `next`
    /// is the turn after it, as Outpost, Caravan and Throne Room cards. The turn's first Outpost
    /// stays only when its own turn comes next, until that turn's Clean-up (Q-0016, option A,
    /// with the two cases that question lists); each Caravan stays; each Throne Room stays once
    /// when it played directly at least one Duration card that stays, whatever else it played,
    /// and not when it played only a Throne Room that did (seaside.md); each Royal Carriage
    /// called stays while the card it replayed stays (`Carriage`).
    fn in_play_after(player: u8, next: T, played: &Played) -> [u16; 4] {
        let outpost = played.outposts > 0 && next == (player, O);
        let thrones = played.thrones.iter().filter(|t| t.caravan || t.first_outpost && outpost).count();
        let carriages = played
            .carriages
            .iter()
            .filter(|&&c| c == Carriage::Caravan || c == Carriage::FirstOutpost && outpost)
            .count();
        [u16::from(outpost), played.caravans, thrones as u16, carriages as u16]
    }

    /// Turn-structure 11.2 and the tie rule: more points win; on a tie the player with fewer
    /// normal turns wins, extra turns not counted, and equal turns share the win. Normal turns
    /// alternate from P0, so P0 is one ahead exactly when it had the last one.
    fn winner(&self, vp: [i16; 2]) -> Option<u8> {
        match vp[0].cmp(&vp[1]) {
            core::cmp::Ordering::Greater => Some(0),
            core::cmp::Ordering::Less => Some(1),
            core::cmp::Ordering::Equal if self.last_normal == 0 => Some(1),
            core::cmp::Ordering::Equal => None,
        }
    }
}

/// What the exploration merges states on: the parts of a `State` that decide which turn comes
/// later and how the properties judge it. `drop` blanks one component, a planted omission that
/// the sufficiency check must catch.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Key {
    queue: Vec<T>,
    player: u8,
    kind: u8,
    previous_was_mine: bool,
    p0_ahead: bool,
    /// Empty but with `Config::reviewer`.
    reviewer: Vec<i32>,
}

const COMPONENTS: [&str; 5] = [
    "ExtraTurns::queue, in order",
    "Turn::player",
    "Turn::kind",
    "Turn::previous_was_mine",
    "Tokens::normal_turns, P0 ahead of P1",
];

fn key(s: &State, drop: Option<usize>) -> Key {
    let mut k = Key {
        queue: s.extra.queue.as_slice().iter().map(|e| (e.player.0, code(e.kind))).collect(),
        player: s.turn.player.0,
        kind: code(s.turn.kind),
        previous_was_mine: s.turn.previous_was_mine,
        p0_ahead: s.tokens[0].normal_turns > s.tokens[1].normal_turns,
        reviewer: Vec::new(),
    };
    match drop {
        Some(0) => k.queue.clear(),
        Some(1) => k.player = 0,
        Some(2) => k.kind = 0,
        Some(3) => k.previous_was_mine = false,
        Some(4) => k.p0_ahead = false,
        _ => {}
    }
    k
}

fn inert(c: CardId) -> bool {
    let t = info(c).types;
    !t.has(Types::ACTION) && !t.has(Types::TREASURE)
}

/// Draws stopped after this many cards in one transition: a step that never returns draws a
/// hand each forced turn, and this ends it with a panic the exploration reports.
const DRAW_CAP: u32 = 1_000;

/// The exploration's source of chance. A deck draw takes a card that is neither Action nor
/// Treasure while the set holds one, so a hand holds an Action only where `prep` put it. Every
/// transition starts from the same seed, so a transition is a function of the state.
struct Draws {
    rng: Rng,
    left: u32,
}

impl Draws {
    fn new() -> Draws {
        Draws { rng: Rng::new(20261217), left: DRAW_CAP }
    }
}

impl Chance for Draws {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        assert!(self.left > 0, "{DRAW_CAP} cards drawn in one transition: a step that does not return");
        self.left -= 1;
        if ev.kind == DrawKind::Deck {
            if let Some((k, _)) = ev.pool.iter().find(|&(k, _)| inert(ev.kinds.id_of(k))) {
                return DrawPick(k);
            }
        }
        self.rng.card(ev)
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        self.rng.fate(deck, remaining)
    }
}

/// Checks of one transition: per property, how many checks ran and the first that failed.
#[derive(Default)]
struct Verdicts {
    checked: [u64; 8],
    failed: [Option<String>; 8],
}

impl Verdicts {
    fn check(&mut self, property: usize, ok: bool, detail: impl FnOnce() -> String) {
        self.checked[property - 1] += 1;
        if !ok && self.failed[property - 1].is_none() {
            self.failed[property - 1] = Some(detail());
        }
    }

    fn failed_bits(&self) -> u8 {
        self.failed.iter().enumerate().filter(|(_, f)| f.is_some()).fold(0, |b, (i, _)| b | 1 << i)
    }
}

/// One turn being played from a node.
struct Run {
    s: State,
    ch: Draws,
    v: Verdicts,
    /// The turn in progress, as the documents' state has it.
    now: T,
    /// Turns the last step started, and of which kinds: Outpost turns, possessed turns.
    started: u16,
    started_extra: [usize; 2],
    most_started: u16,
    /// The longest the queue of extra turns grew, at any frame of the turn's steps.
    longest_queue: usize,
    possessed_decisions: u64,
}

impl Run {
    fn mv(&mut self, p: Player, m: Move) -> u8 {
        self.s.zones.apply(&self.s.kinds, p, p, m, &mut self.ch).moved
    }

    fn slot(&self, c: CardId) -> Slot {
        self.s.slot_of(c).expect("in the kingdom")
    }

    fn gain(&mut self, p: Player, c: CardId, to: GainTo) {
        let k = self.slot(c);
        assert_eq!(self.mv(p, Move::Gain(k, to)), 1, "harness: the Supply has a {}", c.name());
    }

    fn asks(&self) -> Option<Asker> {
        self.s.decision().map(|d| d.kind.asker)
    }

    fn count(&self, at: Loc, c: CardId) -> u8 {
        self.s.count(at, self.slot(c))
    }

    /// `p`'s cards that a draw can reach or that come back to be drawn: hand, deck, discard pile
    /// and the cards a possessed turn set aside.
    fn cards(&self, p: Player) -> u16 {
        [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::PossessedTrash(p)].map(|l| self.s.size(l)).iter().sum()
    }

    /// Copies of `p`'s draws at the start of its next turn still waiting (Caravan).
    fn start_draws_waiting(&self, p: Player) -> u16 {
        let waiting = |e: &&crate::state::Listener| e.player == p && e.when == When::StartOfTurn && e.frame.is_some();
        self.s.pending.entries().iter().filter(waiting).map(|e| e.count).sum()
    }

    /// `p`'s hand at the first decision of the turn in progress past its start-of-turn window,
    /// where the Caravan draws owed have been made; reached on a copy, so the turn's own plays
    /// still start from its first decision. Test setup on the copy, not counted: when the turn
    /// waits at a start-of-turn choice, `p` gains a Village to hand first, so that with
    /// `auto_single` the turn stops at its Action decision instead of running on unseen.
    fn hand_after_start(&self, p: Player) -> u16 {
        let mut s = self.s;
        let mut ch = Draws::new();
        let number = s.turn.number;
        let starts = |s: &State| s.decision().is_some_and(|d| d.kind.asker == Asker::Turn(Phase::Start));
        if !starts(&s) {
            return s.size(Loc::Hand(p));
        }
        let village = s.slot_of(id::VILLAGE).expect("in the kingdom");
        assert_eq!(
            s.zones.apply(&s.kinds, p, p, Move::Gain(village, GainTo::Hand), &mut ch).moved,
            1,
            "harness: a Village"
        );
        while starts(&s) {
            let c = s.legal().as_slice()[0];
            s.step(c, &mut ch).unwrap_or_else(|e| panic!("harness: {c:?} refused at the start of a turn: {e:?}"));
        }
        assert_eq!(s.turn.number, number, "harness: the start-of-turn choices ended the turn");
        s.size(Loc::Hand(p)) - 1
    }

    /// Answers the decision with `c`: P4 checks who answers it, P6 what the step leaves.
    fn answer(&mut self, c: Choice) {
        let d: Decision = self.s.decision().expect("harness: a decision to answer");
        let possessed = self.now.1 == P;
        let want = Spec::actor(self.now, d.subject.0);
        self.possessed_decisions += u64::from(possessed);
        self.v.check(4, d.actor.0 == want, || {
            format!("{:?} for P{} was answered by P{} in {}", d.kind.asker, d.subject.0, d.actor.0, words(self.now))
        });
        let before = self.s.turn.number;
        let mut steps = Steps::measuring();
        self.s
            .step_with(c, &mut self.ch, &mut steps)
            .unwrap_or_else(|e| panic!("harness: {c:?} refused at {d:?}: {e:?}"));
        self.started = self.s.turn.number - before;
        let m = steps.measured().unwrap_or_default();
        self.started_extra = m.extra_turns;
        self.longest_queue = self.longest_queue.max(m.queue);
        self.most_started = self.most_started.max(self.started);
        let paused = self.s.result.is_some() || self.s.stack.last().is_some_and(|f| f.asking(&self.s).is_some());
        let started = self.started;
        self.v.check(6, paused && started <= 2, || {
            format!("one step started {started} turns and left the game paused at a decision or over: {paused}")
        });
    }

    fn play(&mut self, c: CardId) {
        assert_eq!(self.asks(), Some(Asker::Turn(Phase::Action)), "harness: the Action decision, to play {}", c.name());
        self.answer(Choice::Card(c));
    }

    /// Throne Room, then each target in turn at the Throne Room decisions that follow.
    fn throne(&mut self, targets: &[CardId]) {
        self.play(id::THRONE_ROOM);
        for &c in targets {
            assert_eq!(self.asks(), Some(Asker::Card(id::THRONE_ROOM)), "harness: Throne Room asks, for {}", c.name());
            self.answer(Choice::Card(c));
        }
    }

    /// Test setup, not a game move; the scope's way of choosing what a turn plays. The turn
    /// player's hand becomes exactly the cards `plays` needs, taken from the Supply, and its
    /// Actions become 20 so every play is possible. Cards that are neither Action nor Treasure
    /// stay with their owners; every other card a player has outside play goes to the trash
    /// (they were handed out for earlier plays), and each deck is the rest shuffled, so every
    /// card drawn later is one of those (`Draws`). With `village`, the next hand drawn for the
    /// turn player (under the cards Caravan draws first) and the other player's hand hold a
    /// Village. The Supply is set back to its counts at the start, so no pile runs out.
    fn prep(&mut self, plays: Plays, village: bool, supply: &[(Slot, u8)]) {
        let x = self.s.turn.player;
        let y = x.other();
        for k in self.s.kinds.slots() {
            let keep = inert(self.s.id(k));
            while self.s.count(Loc::Hand(x), k) > 0 {
                self.mv(x, if keep { Move::Discard(k, Loc::Hand(x)) } else { Move::Trash(k, Loc::Hand(x)) });
            }
            while !keep && self.s.count(Loc::Hand(y), k) > 0 {
                self.mv(y, Move::Trash(k, Loc::Hand(y)));
            }
        }
        for p in [x, y] {
            self.mv(p, Move::DeckToDiscard);
            for k in self.s.kinds.slots() {
                while !inert(self.s.id(k)) && self.s.count(Loc::Discard(p), k) > 0 {
                    self.mv(p, Move::Trash(k, Loc::Discard(p)));
                }
            }
            self.mv(p, Move::Shuffle);
        }
        if village {
            let over = self.start_draws_waiting(x) + plays.caravan_plays() as u16;
            for _ in 0..over {
                assert_eq!(self.mv(x, Move::Draw), 1, "harness: a card to cover the Village with");
            }
            self.gain(x, id::VILLAGE, GainTo::Hand);
            let village = self.slot(id::VILLAGE);
            self.mv(x, Move::Topdeck(village));
            for k in self.s.kinds.slots() {
                while self.s.count(Loc::Hand(x), k) > 0 {
                    self.mv(x, Move::Topdeck(k));
                }
            }
            self.gain(y, id::VILLAGE, GainTo::Hand);
        }
        for c in plays.cards() {
            self.gain(x, c, GainTo::Hand);
        }
        for &(k, n) in supply {
            self.s.zones.set_supply(k, n);
        }
        self.s.turn.actions = 20;
    }

    fn drive(&mut self, plays: Plays) {
        while self.asks() == Some(Asker::Turn(Phase::Start)) {
            let c = self.s.legal().as_slice()[0];
            self.answer(c);
        }
        match plays.outpost {
            3 => self.throne(&[id::OUTPOST]),
            n => (0..n).for_each(|_| self.play(id::OUTPOST)),
        }
        match plays.possession {
            3 => self.throne(&[id::POSSESSION]),
            n => (0..n).for_each(|_| self.play(id::POSSESSION)),
        }
        match plays.caravan {
            1 => self.play(id::CARAVAN),
            2 => self.throne(&[id::CARAVAN]),
            3 => self.throne(&[id::THRONE_ROOM, id::CARAVAN, id::CARAVAN]),
            _ => {}
        }
    }

    /// Test setup, not a game move: the Province pile leaves the Supply before the turn's plays,
    /// so its end condition holds when the turn ends.
    fn empty_provinces(&mut self) {
        let k = self.slot(id::PROVINCE);
        while self.s.count(Loc::Supply, k) > 0 {
            self.mv(Player::P0, Move::Trash(k, Loc::Supply));
        }
    }

    /// Stop, or the first choice where Stop is not offered, until a later turn returns a
    /// decision or the game is over.
    fn finish(&mut self, number: u16) {
        for _ in 0..100 {
            if self.s.result.is_some() || self.s.turn.number > number {
                return;
            }
            let legal = self.s.legal();
            let c = if legal.as_slice().contains(&Choice::Stop) { Choice::Stop } else { legal.as_slice()[0] };
            self.answer(c);
        }
        panic!("harness: the turn did not end within 100 decisions");
    }
}

/// A transition's outcome, compared across the witnesses of a key.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Outcome {
    Next { turn: T, key: Key, spec: Option<Spec>, failed: u8 },
    End { winner: Option<u8>, failed: u8 },
    Panic(String),
}

/// What two witnesses' outcomes of one action disagree on first, if anything.
fn differs(x: &Outcome, y: &Outcome) -> Option<&'static str> {
    match (x, y) {
        (
            Outcome::Next { turn: a, key: ka, spec: sa, failed: fa },
            Outcome::Next { turn: b, key: kb, spec: sb, failed: fb },
        ) => {
            if a != b {
                Some("the next turn")
            } else if ka != kb {
                Some("the next key")
            } else if sa != sb {
                Some("the documents' state after")
            } else if fa != fb {
                Some("the properties' verdicts")
            } else {
                None
            }
        }
        (Outcome::End { winner: a, failed: fa }, Outcome::End { winner: b, failed: fb }) => {
            if a != b {
                Some("the winner")
            } else if fa != fb {
                Some("the properties' verdicts")
            } else {
                None
            }
        }
        _ if x == y => None,
        _ => Some("whether the game ends or panics"),
    }
}

#[derive(Clone)]
struct Node {
    s: State,
    spec: Spec,
    /// The turn before the one in progress, for `Config::reviewer`.
    before: Option<T>,
    /// The Caravan draws each player other than the turn's is owed at its next turn, from the
    /// plays the transitions made (`Spec::owed`).
    owed: [u16; 2],
    path: Vec<String>,
}

/// Counts of one exploration.
#[derive(Default)]
struct Tally {
    checked: [u64; 8],
    violations: [u64; 8],
    examples: [Option<String>; 8],
    keys: usize,
    transitions: u64,
    keys_with_several_witnesses: usize,
    witnesses: usize,
    witness_pairs: u64,
    outcomes_compared: u64,
    /// Disagreements between witnesses of one key, by what disagreed, each with its first
    /// example.
    mismatches: std::collections::BTreeMap<&'static str, (u64, String)>,
    panics: u64,
    longest_queue: usize,
    ends: u64,
    ends_with_turns_waiting: u64,
    ties: u64,
    turns_with_no_decision: u64,
    most_turns_per_step: u16,
    choice_dependent: u64,
    /// Turn ends at which one player has two different extra turns waiting, so the order chosen
    /// could matter.
    several_waiting: u64,
    boundaries_unobserved: u64,
    possessed_decisions: u64,
    seconds: f64,
}

impl Tally {
    fn violations(&self) -> u64 {
        self.violations.iter().sum::<u64>()
    }

    fn mismatches(&self) -> u64 {
        self.mismatches.values().map(|m| m.0).sum()
    }

    fn mismatch(&mut self, what: &'static str, example: impl FnOnce() -> String) {
        self.mismatches.entry(what).or_insert_with(|| (0, example())).0 += 1;
    }

    fn record(&mut self, v: &Verdicts, path: &[String], action: &Action, now: T) {
        for i in 0..8 {
            self.checked[i] += v.checked[i];
            if let Some(f) = &v.failed[i] {
                self.violations[i] += 1;
                if self.examples[i].is_none() {
                    self.examples[i] = Some(story(path, now, action, f));
                }
            }
        }
    }

    fn print(&self, name: &str) {
        println!(
            "{name}: keys={} witnesses={} transitions={} keys_with_several_witnesses={} witness_pairs={} \
             outcomes_compared={} key_mismatches={} panics={} seconds={:.1}",
            self.keys,
            self.witnesses,
            self.transitions,
            self.keys_with_several_witnesses,
            self.witness_pairs,
            self.outcomes_compared,
            self.mismatches(),
            self.panics,
            self.seconds
        );
        println!(
            "{name}: longest_queue={} ends={} ends_with_turns_waiting={} ties={} turns_with_no_decision={} \
             most_turns_per_step={} several_waiting={} choice_dependent={} boundaries_unobserved={} possessed_decisions={}",
            self.longest_queue,
            self.ends,
            self.ends_with_turns_waiting,
            self.ties,
            self.turns_with_no_decision,
            self.most_turns_per_step,
            self.several_waiting,
            self.choice_dependent,
            self.boundaries_unobserved,
            self.possessed_decisions
        );
        for (i, p) in PROPERTIES.iter().enumerate() {
            println!("{name}: {p}: checked={} violations={}", self.checked[i], self.violations[i]);
            if let Some(e) = &self.examples[i] {
                println!("  counterexample ({}): {e}", READINGS[i]);
            }
        }
        for (what, (n, e)) in &self.mismatches {
            println!("  key mismatch, {what} ({n}): {e}");
        }
    }
}

fn story(path: &[String], now: T, action: &Action, what: &str) -> String {
    let mut s: Vec<String> = path.to_vec();
    s.push(format!("{} {action}", words(now)));
    format!("{}; then {what}", s.join("; "))
}

/// What one exploration covers.
struct Config {
    auto_single: bool,
    /// The Caravan parts of `Plays` to try (0 to 3).
    caravans: &'static [u8],
    witnesses: usize,
    /// A key component to leave out (`COMPONENTS`), to show the check catches its omission.
    drop: Option<usize>,
    /// Merge on reviewer A's finer key instead (pull request 21, `review_turns.rs`): the key,
    /// and the normal-turn difference, each player's Outposts, Caravans, Throne Rooms and
    /// Possessions in play, the pending entries, the turn before, and the documents' waiting
    /// turns. With one witness, to compare the size of the closure with that review's.
    reviewer: bool,
}

fn actions(cfg: &Config) -> Vec<Action> {
    let plays = Plays::all(cfg.caravans);
    let villages: &[bool] = if cfg.auto_single { &[false, true] } else { &[false] };
    let mut v = Vec::new();
    for &p in &plays {
        for &village in villages {
            v.push(Action { plays: p, village, end: false });
        }
    }
    v.extend(plays.iter().map(|&p| Action { plays: p, village: false, end: true }));
    v
}

/// The first node: P0's Action decision of turn 1. Test setup, not game moves: the Copper and
/// Curse piles leave the Supply, so a hand of no Action and no Treasure has only forced choices
/// and buys nothing; each player's Coppers go to the trash and each gets three Estates, three
/// Duchies, three Provinces and five Curses, the same for both, so the points stay equal (28
/// each) and every end is decided by the tie rule; P0 holds a Village.
fn first_node(auto_single: bool) -> (Node, Vec<(Slot, u8)>) {
    let mut ch = Draws::new();
    ch.left = u32::MAX;
    let s = Kingdom::from_names(&KINGDOM, &[]).expect("runs").start(Rules { auto_single }, &mut ch).expect("setup");
    let mut r = Run {
        s,
        ch,
        v: Verdicts::default(),
        now: (0, N),
        started: 0,
        started_extra: [0; 2],
        most_started: 0,
        longest_queue: 0,
        possessed_decisions: 0,
    };
    for p in [Player::P0, Player::P1] {
        for k in r.s.kinds.slots() {
            while r.s.count(Loc::Hand(p), k) > 0 {
                r.mv(p, Move::Discard(k, Loc::Hand(p)));
            }
        }
        r.mv(p, Move::DeckToDiscard);
        let copper = r.slot(id::COPPER);
        while r.s.count(Loc::Discard(p), copper) > 0 {
            r.mv(p, Move::Trash(copper, Loc::Discard(p)));
        }
        for (c, n) in [(id::ESTATE, 3), (id::DUCHY, 3), (id::PROVINCE, 3), (id::CURSE, 5)] {
            (0..n).for_each(|_| r.gain(p, c, GainTo::Discard));
        }
        r.mv(p, Move::Shuffle);
        (0..5).for_each(|_| {
            r.mv(p, Move::Draw);
        });
    }
    let copper = r.slot(id::COPPER);
    while r.s.count(Loc::Supply, copper) > 0 {
        r.mv(Player::P0, Move::Trash(copper, Loc::Supply));
    }
    let supply: Vec<(Slot, u8)> = r.s.kinds.slots().map(|k| (k, r.s.count(Loc::Supply, k))).collect();
    r.gain(Player::P0, id::VILLAGE, GainTo::Hand);
    assert!(r.s.stack.pop().is_some_and(|f| f.asking(&r.s).is_some()), "harness: turn 1 is at a decision");
    r.s.turn.phase = Phase::Action;
    r.s.stack.push(Frame::Engine(EngineFrame::ActionPhase(ActionPhase { player: Player::P0 })));
    r.s.run(&mut r.ch);
    assert_eq!(r.asks(), Some(Asker::Turn(Phase::Action)), "harness: P0's Action decision of turn 1");
    (Node { s: r.s, spec: Spec::start(), before: None, owed: [0, 0], path: Vec::new() }, supply)
}

/// One action from `node`: the turn, the checks at the turn boundaries it crosses, and the next
/// node when the game goes on.
fn transition(
    node: &Node,
    a: &Action,
    supply: &[(Slot, u8)],
    drop: Option<usize>,
    t: &mut Tally,
) -> (Outcome, Option<Node>) {
    let mut r = Run {
        s: node.s,
        ch: Draws::new(),
        v: Verdicts::default(),
        now: node.spec.now,
        started: 0,
        started_extra: [0; 2],
        most_started: 0,
        longest_queue: 0,
        possessed_decisions: 0,
    };
    let number = r.s.turn.number;
    let x = Player(node.spec.now.0);
    r.prep(a.plays, a.village, supply);
    let held = [Player::P0, Player::P1].map(|p| r.s.size(Loc::Hand(p)));
    if a.end {
        r.empty_provinces();
    }
    r.drive(a.plays);
    r.finish(number);
    t.most_turns_per_step = t.most_turns_per_step.max(r.most_started);
    t.longest_queue = t.longest_queue.max(r.longest_queue);
    t.possessed_decisions += r.possessed_decisions;
    let mut after = node.spec.clone();
    after.reserve(&a.plays.played());
    if a.end {
        let over = r.s.result;
        let hand = r.s.size(Loc::Hand(x));
        let drawn = Spec::drawn(&a.plays.played(), r.cards(x), 0);
        r.v.check(7, over.is_some() && r.s.turn.number == number && r.s.decision().is_none() && hand > 0, || {
            format!(
                "the Province pile ran out and after the turn: over={}, turn {} (was {number}), P{}'s next hand {hand}",
                over.is_some(),
                r.s.turn.number,
                x.0
            )
        });
        r.v.check(4, hand == drawn, || {
            format!(
                "the game ended after {} and P{}'s hand is {hand} cards, where {drawn} were drawn",
                words(node.spec.now),
                x.0
            )
        });
        t.ends += 1;
        t.ends_with_turns_waiting += u64::from(!after.waiting.is_empty());
        let mut winner = None;
        if let Some(res) = over {
            winner = res.winner.map(|p| p.0);
            let want = node.spec.winner(res.vp);
            t.ties += u64::from(res.vp[0] == res.vp[1]);
            r.v.check(8, winner == want, || {
                format!(
                    "the game ended {:?} to {:?} points with the winner {winner:?}; P0 has had {} normal turns more than P1, so the winner is {want:?}",
                    res.vp[0],
                    res.vp[1],
                    u8::from(node.spec.last_normal == 0)
                )
            });
        }
        t.record(&r.v, &node.path, a, node.spec.now);
        return (Outcome::End { winner, failed: r.v.failed_bits() }, None);
    }
    let w = turn_of(&r.s);
    let queue: Vec<T> =
        sorted(&r.s.extra.queue.as_slice().iter().map(|e| (e.player.0, code(e.kind))).collect::<Vec<_>>());
    let nothing = r.started == 2;
    t.turns_with_no_decision += u64::from(nothing);
    let between = nothing.then(|| {
        let mut kinds = [r.started_extra[0], r.started_extra[1]];
        if w.1 != N {
            kinds[w.1 as usize - 1] -= 1;
        }
        if kinds[0] > 0 {
            O
        } else if kinds[1] > 0 {
            P
        } else {
            N
        }
    });
    let firsts = after.next();
    let turns: BTreeSet<T> = firsts.iter().map(|f| f.0).collect();
    t.choice_dependent += u64::from(turns.len() > 1);
    let several = |p: u8| after.waiting.iter().filter(|w| w.0 == p).collect::<BTreeSet<_>>().len() > 1;
    t.several_waiting += u64::from(several(0) || several(1));
    let mut paths: Vec<(Option<T>, Spec)> = Vec::new();
    for (first, rest) in firsts {
        match between {
            None => paths.push((None, after.then(first, rest))),
            Some(kind) if kind == first.1 => {
                let v = after.then(first, rest);
                for (second, rest) in v.next() {
                    paths.push((Some(first), v.then(second, rest)));
                }
            }
            Some(_) => {}
        }
    }
    let dropped = r.s.extra.dropped;
    let matched = paths.iter().find(|(_, s)| s.now == w && sorted(&s.waiting) == queue).cloned();
    let mut named: Vec<String> = paths
        .iter()
        .map(|(v, s)| format!("{}{}", v.map_or(String::new(), |v| words(v) + " then "), words(s.now)))
        .collect();
    if named.is_empty() {
        named.push(format!(
            "only {} first, but a turn of another kind came before it",
            turns.iter().map(|&t| words(t)).collect::<Vec<_>>().join(" or ")
        ));
    }
    r.v.check(3, paths.iter().any(|(_, s)| s.now == w), || {
        format!("the engine took {} where the documents name {}", words(w), named.join(" or "))
    });
    r.v.check(1, dropped == 0 && (matched.is_some() || !paths.iter().any(|(_, s)| s.now == w)), || {
        let want: Vec<Vec<T>> = paths.iter().filter(|(_, s)| s.now == w).map(|(_, s)| sorted(&s.waiting)).collect();
        format!("{dropped} extra turns dropped; waiting {queue:?} where the documents leave {want:?}")
    });
    let v_turn = matched.as_ref().and_then(|m| m.0);
    let mut seq: Vec<(T, Plays)> = vec![(node.spec.now, a.plays)];
    if let Some(v) = v_turn {
        seq.push((v, Plays::NOTHING));
    }
    let mut at = node.spec.clone();
    for tt in seq.iter().skip(1).map(|s| s.0).chain([w]) {
        let (prev, prev_mine) = (at.now, at.prev_mine);
        r.v.check(2, at.allowed(tt), || {
            let row = if prev_mine { ", which itself followed a turn of the same player" } else { "" };
            format!("{} followed {}{row}", words(tt), words(prev))
        });
        at = at.then(tt, Vec::new());
    }
    let last_of = |p: u8| seq.iter().rposition(|(tt, _)| tt.0 == p).map(|i| (seq[i].0, seq[i].1.played()));
    // With a turn in between that the documents' rule does not name, the boundaries are not known.
    let boundaries = if nothing && v_turn.is_none() { [].as_slice() } else { [Player::P0, Player::P1].as_slice() };
    for &p in boundaries {
        let Some(i) = seq.iter().rposition(|(tt, _)| tt.0 == p.0) else { continue };
        let (tt, pl) = seq[i];
        let following = seq.get(i + 1).map_or(w, |f| f.0);
        let base = Spec::drawn(&pl.played(), r.cards(p), 0);
        let hand = r.s.size(Loc::Hand(p));
        if following.0 != p.0 {
            r.v.check(4, hand == base, || {
                format!("after {} P{}'s hand is {hand} cards, where {base} were drawn", words(tt), p.0)
            });
        }
        let [o, c, tr, _] = Spec::in_play_after(p.0, following, &pl.played());
        let want = [o, c, tr, 0, 0];
        let cards = [id::OUTPOST, id::CARAVAN, id::THRONE_ROOM, id::POSSESSION, id::VILLAGE];
        let got = cards.map(|c| u16::from(r.count(Loc::InPlay(p), c)));
        r.v.check(5, got == want, || {
            format!(
                "after the Clean-up of {} P{} has in play Outpost, Caravan, Throne Room, Possession, Village {got:?}, the documents {want:?}",
                words(tt),
                p.0
            )
        });
    }
    if !boundaries.is_empty() {
        let q = Player(w.0);
        let cards = r.cards(q);
        let (before, owed, from) = match last_of(q.0) {
            Some((tt, pl)) => {
                (Spec::drawn(&pl, cards, 0), Spec::owed(&pl), format!("drawn in the Clean-up of {}", words(tt)))
            }
            None => (held[q.index()], node.owed[q.index()], "as the harness left it".to_string()),
        };
        let hand = r.hand_after_start(q);
        r.v.check(4, hand == Spec::start_hand(before, owed, 0, cards), || {
            format!(
                "at the first decision of {} past its start, P{}'s hand is {hand} cards, where it held {before} ({from}) and was owed {owed} Caravan draws",
                words(w),
                q.0
            )
        });
    }
    if seq.len() == 2 && seq[1].0 .0 == seq[0].0 .0 {
        t.boundaries_unobserved += 1;
    }
    let owed = [0, 1].map(|p| match last_of(p) {
        _ if p == w.0 => 0,
        Some((_, pl)) => Spec::owed(&pl),
        None => node.owed[p as usize],
    });
    let mut desc = format!("{} {}", words(node.spec.now), a);
    if let Some(v) = v_turn {
        desc.push_str(&format!("; {} plays nothing, every choice forced", words(v)));
    }
    t.record(&r.v, &node.path, a, node.spec.now);
    let failed = r.v.failed_bits();
    let next = matched.as_ref().filter(|_| failed == 0).map(|(_, spec)| {
        let mut path = node.path.clone();
        path.push(desc);
        Node { s: r.s, spec: spec.clone(), before: Some(v_turn.unwrap_or(node.spec.now)), owed, path }
    });
    (Outcome::Next { turn: w, key: key(&r.s, drop), spec: matched.map(|m| m.1), failed }, next)
}

/// Parts of a state the key leaves out: per player, the Outposts, Caravans, Throne Rooms and
/// Possessions in play, the hand size, the Caravan draws and Outpost holds waiting, the deck
/// size; and the decision the node is at. A key takes a new witness only when its shade differs
/// from every witness the key has, so the witnesses differ in what the key claims not to need.
/// The shade also holds the whole key, so that with a component left out (`Config::drop`) the
/// witnesses differ in that component too.
fn shade(s: &State) -> (Key, Vec<u16>) {
    let mut v = Vec::new();
    for p in [Player::P0, Player::P1] {
        for c in [id::OUTPOST, id::CARAVAN, id::THRONE_ROOM, id::POSSESSION] {
            v.push(s.slot_of(c).map_or(0, |k| s.count(Loc::InPlay(p), k)) as u16);
        }
        v.push(s.size(Loc::Hand(p)));
        v.push(s.size(Loc::Deck(p)));
        for (when, held) in [(When::StartOfTurn, true), (When::StartOfTurn, false)] {
            let n = s.pending.entries().iter().filter(|e| e.player == p && e.when == when && e.frame.is_some() == held);
            v.push(n.map(|e| e.count).sum());
        }
    }
    v.push(s.decision().map_or(0, |d| d.kind.step as u16 + 1));
    (key(s, None), v)
}

struct Entry {
    path: Vec<String>,
    states: Vec<State>,
    shades: Vec<(Key, Vec<u16>)>,
    spec: Spec,
    outcomes: Option<Vec<Outcome>>,
}

fn node_key(n: &Node, cfg: &Config) -> Key {
    let mut k = key(&n.s, cfg.drop);
    if cfg.reviewer {
        let s = &n.s;
        let v = &mut k.reviewer;
        v.push(s.tokens[0].normal_turns as i32 - s.tokens[1].normal_turns as i32);
        for p in [Player::P0, Player::P1] {
            for c in [id::OUTPOST, id::CARAVAN, id::THRONE_ROOM, id::POSSESSION] {
                v.push(s.slot_of(c).map_or(0, |k| s.count(Loc::InPlay(p), k)) as i32);
            }
        }
        let mut pending: Vec<[i32; 4]> = s
            .pending
            .entries()
            .iter()
            .map(|e| {
                [e.player.0 as i32, (e.policy.life == Life::NextStart) as i32, e.frame.is_some() as i32, e.count as i32]
            })
            .collect();
        pending.sort();
        pending.dedup();
        v.push(-1);
        v.extend(pending.concat());
        v.push(-1);
        v.extend(n.before.map_or([-1, -1], |b| [b.0 as i32, b.1 as i32]));
        v.extend(n.spec.waiting.iter().flat_map(|w| [w.0 as i32, w.1 as i32]));
        v.push(n.spec.last_normal as i32);
    }
    k
}

/// Explores every node reachable from the first one, merging on `key`, until no new key appears.
fn explore(cfg: &Config) -> Tally {
    let start = Instant::now();
    let mut t = Tally::default();
    let actions = actions(cfg);
    let (first, supply) = first_node(cfg.auto_single);
    let mut known: HashMap<Key, Entry> = HashMap::new();
    let entry = |n: &Node| Entry {
        path: n.path.clone(),
        states: vec![n.s],
        shades: vec![shade(&n.s)],
        spec: n.spec.clone(),
        outcomes: None,
    };
    known.insert(node_key(&first, cfg), entry(&first));
    let mut open = VecDeque::from([first]);
    while let Some(node) = open.pop_front() {
        let mut outcomes = Vec::with_capacity(actions.len());
        for a in &actions {
            t.transitions += 1;
            let run = catch_unwind(AssertUnwindSafe(|| {
                let mut local = Tally::default();
                let r = transition(&node, a, &supply, cfg.drop, &mut local);
                (r, local)
            }));
            let (outcome, next) = match run {
                Ok(((outcome, next), local)) => {
                    t.absorb(local);
                    (outcome, next)
                }
                Err(e) => {
                    let msg = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|m| m.to_string()))
                        .unwrap_or_default();
                    t.panics += 1;
                    t.checked[5] += 1;
                    t.violations[5] += 1;
                    if t.examples[5].is_none() {
                        t.examples[5] = Some(story(&node.path, node.spec.now, a, &format!("the turn panicked: {msg}")));
                    }
                    (Outcome::Panic(msg), None)
                }
            };
            outcomes.push(outcome);
            let Some(n) = next else { continue };
            let k = node_key(&n, cfg);
            match known.get_mut(&k) {
                None => {
                    known.insert(k, entry(&n));
                    open.push_back(n);
                }
                Some(e) if e.states.len() < cfg.witnesses && !e.shades.contains(&shade(&n.s)) => {
                    if e.spec != n.spec {
                        t.mismatch("the documents' state", || {
                            format!(
                                "{k:?} holds {:?}, reached by: {}; and {:?}, reached by: {}",
                                e.spec,
                                e.path.join("; "),
                                n.spec,
                                n.path.join("; ")
                            )
                        });
                    }
                    e.states.push(n.s);
                    e.shades.push(shade(&n.s));
                    open.push_back(n);
                }
                Some(_) => {}
            }
        }
        let k = node_key(&node, cfg);
        let e = known.get_mut(&k).expect("every node opened has its entry");
        match &e.outcomes {
            None => e.outcomes = Some(outcomes),
            Some(first) => {
                t.witness_pairs += 1;
                let first_path = e.path.clone();
                for (i, (x, y)) in first.clone().iter().zip(&outcomes).enumerate() {
                    t.outcomes_compared += 1;
                    if let Some(what) = differs(x, y) {
                        t.mismatch(what, || {
                            format!(
                                "{k:?}, then {}: {x:?} from the witness reached by: {}; {y:?} from the one reached by: {}",
                                actions[i],
                                first_path.join("; "),
                                node.path.join("; ")
                            )
                        });
                    }
                }
            }
        }
    }
    t.keys = known.len();
    t.keys_with_several_witnesses = known.values().filter(|e| e.states.len() > 1).count();
    t.witnesses = known.values().map(|e| e.states.len()).sum();
    t.seconds = start.elapsed().as_secs_f64();
    t
}

impl Tally {
    fn absorb(&mut self, o: Tally) {
        for i in 0..8 {
            self.checked[i] += o.checked[i];
            self.violations[i] += o.violations[i];
            if self.examples[i].is_none() {
                self.examples[i] = o.examples[i].clone();
            }
        }
        self.longest_queue = self.longest_queue.max(o.longest_queue);
        self.ends += o.ends;
        self.ends_with_turns_waiting += o.ends_with_turns_waiting;
        self.ties += o.ties;
        self.turns_with_no_decision += o.turns_with_no_decision;
        self.most_turns_per_step = self.most_turns_per_step.max(o.most_turns_per_step);
        self.choice_dependent += o.choice_dependent;
        self.several_waiting += o.several_waiting;
        self.boundaries_unobserved += o.boundaries_unobserved;
        self.possessed_decisions += o.possessed_decisions;
    }
}

fn load_average() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| std::fs::read_to_string("/proc/loadavg").ok().map(|s| s.trim().to_string()))
        .unwrap_or_else(|| "unknown".to_string())
}

/// Runs both rule settings with `caravans`, prints every count, and fails on any violation or
/// key mismatch.
fn verify(name: &str, caravans: &'static [u8], witnesses: usize) {
    println!("{name}: load average at the start {}", load_average());
    let mut bad = 0;
    for auto_single in [false, true] {
        let t = explore(&Config { auto_single, caravans, witnesses, drop: None, reviewer: false });
        let label = format!("{name} auto_single={auto_single}");
        t.print(&label);
        bad += t.violations() + t.mismatches();
        for (i, c) in t.checked.iter().enumerate() {
            assert!(*c > 0, "{label}: {} was never checked", PROPERTIES[i]);
        }
    }
    println!("{name}: load average at the end {}", load_average());
    assert_eq!(bad, 0, "{name}: violations or key mismatches, printed above");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What plain `cargo test` (and so CI) runs: all 64 sets of plays, Throne Room on Throne Room
    /// included, with at most 3 witnesses per key.
    #[test]
    fn the_turn_sequence_holds_in_the_reduced_scope() {
        verify("reduced", &[0, 1, 2, 3], 3);
    }

    /// The same 64 sets of plays with at most 64 witnesses per key. Run in release:
    /// `cargo test --release --locked --lib verify_turns -- --ignored --nocapture`.
    #[test]
    #[ignore = "the full run; see the skill verify-turn-sequence"]
    fn the_turn_sequence_holds_for_every_order_of_plays() {
        verify("full", &[0, 1, 2, 3], 64);
    }

    /// Reviewer A's closure of pull request 21, merged on its finer key over the same plays (no
    /// Throne Room on Throne Room), `auto_single` off, one witness per key: the counts to set
    /// beside its `nodes=433 transitions=41568`.
    #[test]
    #[ignore = "the comparison with the review's closure; see the skill verify-turn-sequence"]
    fn reviewer_a_s_closure_in_this_harness() {
        let t = explore(&Config { auto_single: false, caravans: &[0, 1, 2], witnesses: 1, drop: None, reviewer: true });
        t.print("reviewer key");
        assert_eq!(t.violations(), 0);
    }

    /// Each component of the key, left out, lets two states merge that the check then tells
    /// apart.
    #[test]
    #[ignore = "the planted omissions; see the skill verify-turn-sequence"]
    fn the_check_catches_each_component_left_out_of_the_key() {
        for (i, c) in COMPONENTS.iter().enumerate() {
            let mut caught = 0;
            for auto_single in [false, true] {
                let t = explore(&Config {
                    auto_single,
                    caravans: &[0, 1, 2, 3],
                    witnesses: 64,
                    drop: Some(i),
                    reviewer: false,
                });
                println!(
                    "without {c} (auto_single={auto_single}): keys={} witness_pairs={} outcomes_compared={} key_mismatches={} violations={}",
                    t.keys,
                    t.witness_pairs,
                    t.outcomes_compared,
                    t.mismatches(),
                    t.violations()
                );
                for (what, (n, e)) in &t.mismatches {
                    println!("  {what} ({n}): {e}");
                }
                caught += t.mismatches();
            }
            assert!(caught > 0, "leaving out {c} went unnoticed");
        }
    }
}
