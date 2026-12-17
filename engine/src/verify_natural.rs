//! The turn sequence with extra turns, checked on complete games that nobody arranged: the
//! self-check's games over every accepted kingdom card, played by its agents, compared at every
//! turn boundary with the same statement of the documents' rule the exploration uses (`Spec`).
//!
//! The exploration (the parent module) follows every order of plays in its scope, but it
//! arranges each state: hands, decks, discard piles, Actions and the Supply. These games arrange
//! nothing, so they reach what the exploration fixes (decks that run out, long discard piles,
//! late turn numbers, the possessed player's set-aside cards), but only along the games their
//! seeds play. Silent turns and queues of three, which the exploration reaches, are rare or
//! absent here. Each check covers a gap of the other; neither is complete.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Instant;

use super::{code, sorted, words, Played, Spec, Throne, N, O, P, READINGS, T};
use crate::chance::Rng;
use crate::decision::{Asker, Choice};
use crate::ids::{id, CardId, Player};
use crate::selfcheck::{choose, Agent, Capped, KINGDOM_CARDS};
use crate::setup::Kingdom;
use crate::state::{Rules, State};
use crate::turn::Phase;
use crate::zones::Loc;

/// Turns after which a game is stopped and counted as capped.
const TURN_CAP: u16 = 1_000;

/// Cards one game may draw before `Capped` stops it: a step that never returns panics instead
/// of hanging the test.
const DRAW_CAP: u64 = 4_000_000;

/// Ten of `KINGDOM_CARDS`. Game `g` forces Outpost and Possession in turn, both, one or neither,
/// so that both extra-turn cards are in play often enough to count; the rest are drawn evenly.
fn kingdom(g: u64, rng: &mut Rng) -> Kingdom {
    let forced: &[&str] = match g % 4 {
        0 => &["Outpost", "Possession"],
        1 => &["Outpost"],
        2 => &["Possession"],
        _ => &[],
    };
    let mut names: Vec<&str> = KINGDOM_CARDS.iter().copied().filter(|n| !forced.contains(n)).collect();
    let n = 10 - forced.len();
    for i in 0..n {
        let j = i + rng.below((names.len() - i) as u32) as usize;
        names.swap(i, j);
    }
    names.truncate(n);
    names.extend(forced);
    Kingdom::from_names(&names, &[]).expect("the self-check's cards")
}

/// What the decisions of one turn show it played, for `Played`, with the times each Throne Room
/// in `played.thrones` has still to ask for a card.
#[derive(Default)]
struct Tracker {
    played: Played,
    asks: Vec<u8>,
    /// Throne Rooms that still ask, the latest last.
    asking: Vec<usize>,
    /// A Throne Room played a Throne Room. With `auto_single`, a forced answer of the inner one
    /// is not returned, and the Throne Rooms' targets can no longer be told apart.
    nested: bool,
}

impl Tracker {
    fn card(&mut self, c: crate::ids::CardId, times: u16, by: Option<usize>) {
        let p = &mut self.played;
        if c == id::OUTPOST {
            if let Some(i) = by.filter(|_| p.outposts == 0) {
                p.thrones[i].first_outpost = true;
            }
            p.outposts += times;
        } else if c == id::POSSESSION {
            p.possessions += times;
        } else if c == id::CARAVAN {
            p.caravans += 1;
            p.caravan_plays += times;
            if let Some(i) = by {
                p.thrones[i].caravan = true;
            }
        } else if c == id::THRONE_ROOM {
            self.nested |= times > 1;
            p.thrones.push(Throne::default());
            self.asks.push(times as u8);
            self.asking.push(self.asks.len() - 1);
        }
    }

    /// The Throne Room whose ask this is: the latest one with asks left.
    fn asker(&mut self) -> Option<usize> {
        while let Some(&i) = self.asking.last() {
            if self.asks[i] == 0 {
                self.asking.pop();
            } else {
                self.asks[i] -= 1;
                return Some(i);
            }
        }
        None
    }

    /// The cards a choice plays: an Action from hand, a card Throne Room plays twice
    /// (Dominion2nd p.14), the card Vassal turned up.
    fn record(&mut self, asker: Asker, step: u8, c: Choice) {
        let throne = asker == Asker::Card(id::THRONE_ROOM) && step == 0;
        match c {
            Choice::Card(card) if asker == Asker::Turn(Phase::Action) && step == 0 => self.card(card, 1, None),
            Choice::Card(card) if throne => {
                let by = self.asker();
                self.card(card, 2, by);
            }
            Choice::Card(card) if asker == Asker::Card(id::VASSAL) && step == 1 => self.card(card, 1, None),
            _ if throne => {
                self.asker();
            }
            _ => {}
        }
    }

    fn finish(self) -> Played {
        self.played
    }
}

impl fmt::Display for Played {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        for (n, name) in [(self.outposts, "Outpost"), (self.possessions, "Possession"), (self.caravan_plays, "Caravan")]
        {
            match n {
                0 => {}
                1 => parts.push(name.to_string()),
                n => parts.push(format!("{name} {n} times")),
            }
        }
        if parts.is_empty() {
            write!(f, "plays no Outpost, Possession or Caravan")
        } else {
            write!(f, "plays {}", parts.join(", "))
        }
    }
}

#[derive(Default)]
struct Tally {
    games: u64,
    capped: u64,
    boundaries: u64,
    /// Boundaries where one step started two turns: the turn between returned no decision.
    jumps: u64,
    outpost_turns: u64,
    possessed_turns: u64,
    /// Extra turns that left the documents' waiting list untaken (the 2023 limits).
    lapsed: u64,
    ends: u64,
    ends_with_turns_waiting: u64,
    ties: u64,
    /// Hands after a Clean-up, compared at the next decision when the next turn is another
    /// player's.
    hands: u64,
    /// Hands shorter than drawn because deck and discard pile ran out.
    short_hands: u64,
    /// Hands compared at a turn's first decision past its start-of-turn window: what the player
    /// held when the turn began, plus the Caravan draws its own record says it is owed.
    start_hands: u64,
    /// Of those, the ones owed at least one draw, and of these the ones where another player's
    /// turn came between the Caravan's turn and this one.
    owed_draws: u64,
    owed_after_another_turn: u64,
    /// Turn starts whose hand was not compared: a turn that returned no decision, or a step from
    /// another player's Action phase that may have changed the hand before the turn began.
    start_hands_unseen: u64,
    in_play: u64,
    /// Boundaries whose Throne Rooms were not compared: nested Throne Rooms under `auto_single`.
    thrones_unseen: u64,
    decisions: u64,
    possessed_decisions: u64,
    /// The latest turn, the largest discard pile and the shortest deck at any boundary, so that
    /// a run shows whether its games reach a case.
    max_turn: u16,
    max_discard: u16,
    min_deck: Option<u16>,
    /// Failures by what failed, each with its count and first example.
    wrong: BTreeMap<&'static str, (u64, String)>,
    seconds: f64,
}

/// Each kind of difference, with the property it breaks: the open questions that property's
/// statement rests on are printed with it (`READINGS`).
const KINDS: [(&str, usize); 9] = [
    ("the turns left waiting", 1),
    ("the next turn", 3),
    ("the hand", 4),
    ("the hand at a turn's start", 4),
    ("who answers", 4),
    ("what stays in play", 5),
    ("turns per step", 6),
    ("the end", 7),
    ("the tie rule", 8),
];

impl Tally {
    fn wrong(&self) -> u64 {
        self.wrong.values().map(|w| w.0).sum()
    }

    fn absorb(&mut self, o: Tally) {
        self.games += o.games;
        self.capped += o.capped;
        self.boundaries += o.boundaries;
        self.jumps += o.jumps;
        self.outpost_turns += o.outpost_turns;
        self.possessed_turns += o.possessed_turns;
        self.lapsed += o.lapsed;
        self.ends += o.ends;
        self.ends_with_turns_waiting += o.ends_with_turns_waiting;
        self.ties += o.ties;
        self.hands += o.hands;
        self.short_hands += o.short_hands;
        self.start_hands += o.start_hands;
        self.owed_draws += o.owed_draws;
        self.owed_after_another_turn += o.owed_after_another_turn;
        self.start_hands_unseen += o.start_hands_unseen;
        self.in_play += o.in_play;
        self.thrones_unseen += o.thrones_unseen;
        self.decisions += o.decisions;
        self.possessed_decisions += o.possessed_decisions;
        self.max_turn = self.max_turn.max(o.max_turn);
        self.max_discard = self.max_discard.max(o.max_discard);
        self.min_deck = self.min_deck.into_iter().chain(o.min_deck).min();
        for (what, (n, e)) in o.wrong {
            self.wrong.entry(what).or_insert((0, e)).0 += n;
        }
        self.seconds += o.seconds;
    }

    fn print(&self, name: &str) {
        println!(
            "{name}: games={} capped={} boundaries={} jumps={} outpost_turns={} possessed_turns={} lapsed={} ends={} \
             ends_with_turns_waiting={} ties={} wrong={} seconds={:.1}",
            self.games,
            self.capped,
            self.boundaries,
            self.jumps,
            self.outpost_turns,
            self.possessed_turns,
            self.lapsed,
            self.ends,
            self.ends_with_turns_waiting,
            self.ties,
            self.wrong(),
            self.seconds
        );
        println!(
            "{name}: hands={} short_hands={} start_hands={} owed_draws={} owed_after_another_turn={} start_hands_unseen={} \
             in_play={} thrones_unseen={} decisions={} possessed_decisions={}",
            self.hands,
            self.short_hands,
            self.start_hands,
            self.owed_draws,
            self.owed_after_another_turn,
            self.start_hands_unseen,
            self.in_play,
            self.thrones_unseen,
            self.decisions,
            self.possessed_decisions
        );
        println!(
            "{name}: max_turn={} max_discard={} min_deck={}",
            self.max_turn,
            self.max_discard,
            self.min_deck.map_or("none".to_string(), |d| d.to_string())
        );
        for (what, (n, e)) in &self.wrong {
            let p = KINDS.iter().find(|k| k.0 == *what).map_or(0, |k| k.1);
            println!("  {what} ({n}; P{p}, {}): {e}", READINGS[p - 1]);
        }
    }
}

fn end_condition(s: &State) -> bool {
    s.slot_of(id::PROVINCE).is_some_and(|k| s.count(Loc::Supply, k) == 0) || s.empty_supply_piles() >= 3
}

/// The hand to compare at the first decision of `player`'s turn past its start-of-turn window:
/// `before`, what it held when the turn began (`own`: drawn in its own Clean-up just before),
/// plus `owed` Caravan draws. `set_aside` counts cards a possessed turn set aside, which come
/// back after that Clean-up's draw.
struct Start {
    player: Player,
    before: u16,
    owed: u16,
    own: bool,
    set_aside: u16,
}

/// One game: its seeds, the documents' state, the Caravan draws each player is owed by its own
/// record of plays, and the turns so far in words for a counterexample.
struct Game {
    g: u64,
    agent: Agent,
    auto_single: bool,
    s: State,
    spec: Spec,
    owed: [u16; 2],
    start: Option<Start>,
    path: Vec<String>,
}

impl Game {
    fn fail(&self, t: &mut Tally, what: &'static str, detail: String) {
        debug_assert!(KINDS.iter().any(|k| k.0 == what), "{what} is in KINDS");
        let tail = &self.path[self.path.len().saturating_sub(4)..];
        let story = format!(
            "game {} ({:?}, auto_single {}){}: {}; then {detail}",
            self.g,
            self.agent,
            self.auto_single,
            if self.path.len() > tail.len() { ", the last turns" } else { "" },
            tail.join("; ")
        );
        t.wrong.entry(what).or_insert((0, story)).0 += 1;
    }

    /// `x`'s hand and in play after the Clean-up of its turn that played `played`, seen at the
    /// next decision. `next` is the turn that follows, if any; when it is `x`'s own, the hand is
    /// compared at its start instead (`Start`), after the Caravan draws. `set_aside` counts the
    /// cards a possessed turn set aside: they come back after the Clean-up draw.
    fn after_cleanup(&self, t: &mut Tally, x: Player, played: &Played, next: Option<T>, set_aside: u16, exact: bool) {
        let s = &self.s;
        if next.is_none_or(|n| n.0 != x.0) {
            let want = Spec::hand(played) as u16;
            let hand = s.size(Loc::Hand(x));
            let (deck, discard) = (s.size(Loc::Deck(x)), s.size(Loc::Discard(x)));
            let ran_out = deck == 0 && discard <= set_aside;
            t.hands += 1;
            t.short_hands += u64::from(hand < want && ran_out);
            if !(hand == want || hand < want && ran_out) {
                self.fail(
                    t,
                    "the hand",
                    format!(
                        "P{}'s hand is {hand} cards with {deck} in its deck and {discard} in its discard pile, where the documents draw {want}",
                        x.0
                    ),
                );
            }
        }
        let Some(next) = next else { return };
        t.in_play += 1;
        let want = Spec::in_play_after(x.0, next, played);
        let n = |c| s.slot_of(c).map_or(0, |k| u16::from(s.count(Loc::InPlay(x), k)));
        let got = [n(id::OUTPOST), n(id::CARAVAN), n(id::THRONE_ROOM)];
        let total = s.size(Loc::InPlay(x));
        let others = total != got.iter().sum::<u16>();
        t.thrones_unseen += u64::from(!exact);
        if got[..2] != want[..2] || others || exact && got[2] != want[2] {
            self.fail(
                t,
                "what stays in play",
                format!(
                    "before {} P{} has in play Outpost, Caravan, Throne Room {got:?} of {total} cards, the documents {want:?}{}",
                    words(next),
                    x.0,
                    if exact { "" } else { " (Throne Rooms not compared)" }
                ),
            );
        }
    }

    /// The comparison `Start` waits for, at the first decision of its turn past the start-of-turn
    /// window: the Caravan draws owed are made by then. Fewer cards only when deck and discard
    /// pile ran out.
    fn start_hand(&self, t: &mut Tally, st: &Start) {
        let s = &self.s;
        let p = st.player;
        let want = st.before + st.owed;
        let hand = s.size(Loc::Hand(p));
        let (deck, discard) = (s.size(Loc::Deck(p)), s.size(Loc::Discard(p)));
        let ran_out = deck == 0 && discard <= st.set_aside;
        t.start_hands += 1;
        t.short_hands += u64::from(hand < want && ran_out);
        t.owed_draws += u64::from(st.owed > 0);
        t.owed_after_another_turn += u64::from(st.owed > 0 && !st.own);
        if !(hand == want || hand < want && ran_out) {
            let from = if st.own { "drawn in its Clean-up" } else { "when the turn began" };
            self.fail(
                t,
                "the hand at a turn's start",
                format!(
                    "at the first decision of {} (turn {}) P{}'s hand is {hand} cards with {deck} in its deck and {discard} in its discard pile, where it held {} ({from}) and was owed {} Caravan draws",
                    words((s.turn.player.0, code(s.turn.kind))),
                    s.turn.number,
                    p.0,
                    st.before,
                    st.owed
                ),
            );
        }
    }
}

/// The seed the oracle's games start from; `NATURAL_SEED` (decimal or 0x hexadecimal) replaces
/// it, to search other games for differences.
const SEED: u64 = 0x7475_726e;

fn seeds(base: u64, g: u64, agent: Agent) -> (u64, u64) {
    let mut r = Rng::new(base ^ g.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (agent as u64) << 60);
    (r.next_u64(), r.next_u64())
}

fn play(base: u64, g: u64, agent: Agent, t: &mut Tally) {
    let (cs, ag) = seeds(base, g, agent);
    let mut chance = Capped::new(cs, DRAW_CAP);
    let mut pick = Rng::new(ag);
    let auto_single = g % 2 == 0;
    let s = kingdom(g, &mut pick).start(Rules { auto_single }, &mut chance).expect("setup");
    let mut game = Game { g, agent, auto_single, s, spec: Spec::start(), owed: [0, 0], start: None, path: Vec::new() };
    let mut tracker = Tracker::default();
    let mut set_aside = 0;
    t.games += 1;
    while let Some(d) = game.s.decision() {
        if game.s.turn.number > TURN_CAP {
            t.capped += 1;
            return;
        }
        if d.kind.asker != Asker::Turn(Phase::Start) {
            if let Some(st) = game.start.take() {
                game.start_hand(t, &st);
            }
        }
        t.decisions += 1;
        t.possessed_decisions += u64::from(game.spec.now.1 == P);
        let want = Spec::actor(game.spec.now, d.subject.0);
        if d.actor.0 != want {
            let detail = format!(
                "{:?} for P{} was answered by P{} in {}",
                d.kind.asker,
                d.subject.0,
                d.actor.0,
                words(game.spec.now)
            );
            game.fail(t, "who answers", detail);
            return;
        }
        let c = choose(agent, d, &game.s.legal(), &mut pick);
        tracker.record(d.kind.asker, d.kind.step, c);
        let x = Player(game.spec.now.0);
        set_aside = set_aside.max(game.s.size(Loc::PossessedTrash(x)));
        let number = game.s.turn.number;
        let held = [Player::P0, Player::P1].map(|p| game.s.size(Loc::Hand(p)));
        let phase = game.s.turn.phase;
        game.s.step(c, &mut chance).expect("a legal choice");
        let started = game.s.turn.number - number;
        if started == 0 && game.s.result.is_none() {
            continue;
        }
        t.boundaries += 1;
        let exact = !(auto_single && tracker.nested);
        let played = std::mem::take(&mut tracker).finish();
        game.spec.reserve(&played);
        game.path.push(format!("{} (turn {number}) {played}", words(game.spec.now)));
        let before = Before { held, phase, set_aside };
        if !boundary(&mut game, t, x, &played, started, before, exact) {
            return;
        }
        set_aside = 0;
    }
}

/// What the step that ended a turn started from: the hands at its decision and that decision's
/// phase; and the cards a possessed turn set aside.
struct Before {
    held: [u16; 2],
    phase: Phase,
    set_aside: u16,
}

/// The checks at the end of `x`'s turn that played `played`, after which `started` turns began.
/// False when the game is over or a check failed, so the game stops.
fn boundary(
    game: &mut Game,
    t: &mut Tally,
    x: Player,
    played: &Played,
    started: u16,
    before: Before,
    exact: bool,
) -> bool {
    let s = &game.s;
    t.max_turn = t.max_turn.max(s.turn.number);
    for p in [Player::P0, Player::P1] {
        t.max_discard = t.max_discard.max(s.size(Loc::Discard(p)));
        t.min_deck = Some(t.min_deck.map_or(s.size(Loc::Deck(p)), |d| d.min(s.size(Loc::Deck(p)))));
    }
    if game.start.take().is_some() {
        t.start_hands_unseen += 1;
    }
    game.owed[x.index()] = Spec::owed(played);
    let waiting = game.spec.waiting.len();
    if let Some(res) = game.s.result {
        t.ends += 1;
        t.ends_with_turns_waiting += u64::from(waiting > 0);
        if started != 0 || !end_condition(&game.s) {
            let detail = format!(
                "the game ended with {started} more turns started; the end condition holds: {}",
                end_condition(&game.s)
            );
            game.fail(t, "the end", detail);
        }
        game.after_cleanup(t, x, played, None, before.set_aside, exact);
        let want = game.spec.winner(res.vp);
        t.ties += u64::from(res.vp[0] == res.vp[1]);
        if res.winner.map(|p| p.0) != want {
            let detail = format!(
                "the game ended {} to {} points with the winner {:?}; P{} had the last normal turn, so the documents name {want:?}",
                res.vp[0], res.vp[1], res.winner, game.spec.last_normal
            );
            game.fail(t, "the tie rule", detail);
        }
        return false;
    }
    if end_condition(&game.s) {
        game.fail(t, "the end", "the end condition holds and another turn started".to_string());
        return false;
    }
    let engine = (game.s.turn.player.0, code(game.s.turn.kind));
    let queue: Vec<T> =
        sorted(&game.s.extra.queue.as_slice().iter().map(|e| (e.player.0, code(e.kind))).collect::<Vec<_>>());
    let mut ways: Vec<Vec<(T, Vec<T>)>> = game.spec.next().into_iter().map(|f| vec![f]).collect();
    if started == 2 {
        t.jumps += 1;
        ways = ways
            .into_iter()
            .flat_map(|w| {
                let (a, rest) = w[0].clone();
                game.spec.then(a, rest).next().into_iter().map(move |b| vec![w[0].clone(), b])
            })
            .collect();
    } else if started != 1 {
        game.fail(t, "turns per step", format!("one step started {started} turns"));
        return false;
    }
    let to_engine: Vec<&Vec<(T, Vec<T>)>> = ways.iter().filter(|w| w.last().is_some_and(|l| l.0 == engine)).collect();
    let Some(way) = to_engine.iter().find(|w| w.last().is_some_and(|l| sorted(&l.1) == queue)) else {
        let named: Vec<String> =
            ways.iter().map(|w| w.iter().map(|(n, _)| words(*n)).collect::<Vec<_>>().join(" then ")).collect();
        if to_engine.is_empty() {
            game.fail(
                t,
                "the next turn",
                format!("the engine took {} where the documents name {}", words(engine), named.join(" or ")),
            );
        } else {
            let want: Vec<Vec<T>> = to_engine.iter().filter_map(|w| w.last().map(|l| sorted(&l.1))).collect();
            game.fail(
                t,
                "the turns left waiting",
                format!("before {} the engine has {queue:?} waiting, the documents {want:?}", words(engine)),
            );
        }
        return false;
    };
    let way = (*way).clone();
    let extra = way.iter().filter(|(n, _)| n.1 != N).count();
    t.lapsed += (waiting - queue.len() - extra) as u64;
    if started == 1 {
        game.after_cleanup(t, x, played, Some(engine), before.set_aside, exact);
        let p = Player(engine.0);
        let own = p == x;
        if own || !matches!(before.phase, Phase::Start | Phase::Action) {
            let held = if own { Spec::hand(played).into() } else { before.held[p.index()] };
            let set_aside = if own { before.set_aside } else { 0 };
            game.start = Some(Start { player: p, before: held, owed: game.owed[p.index()], own, set_aside });
        } else {
            t.start_hands_unseen += 1;
        }
    } else {
        t.start_hands_unseen += 1;
    }
    for (n, rest) in way {
        t.outpost_turns += u64::from(n.1 == O);
        t.possessed_turns += u64::from(n.1 == P);
        game.owed[n.0 as usize] = 0;
        game.spec = game.spec.then(n, rest);
    }
    true
}

fn run(base: u64, agent: Agent, games: u64) -> Tally {
    let start = Instant::now();
    let mut t = Tally::default();
    for g in 0..games {
        play(base, g, agent, &mut t);
    }
    t.seconds = start.elapsed().as_secs_f64();
    t
}

fn env(name: &str) -> Option<u64> {
    let v = std::env::var(name).ok()?;
    let v = v.trim();
    let n = match v.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16),
        None => v.parse(),
    };
    Some(n.unwrap_or_else(|_| panic!("{name}={v} is not a number")))
}

/// Plays `games` games per agent (`NATURAL_GAMES` replaces it in the full run) from `SEED` or
/// `NATURAL_SEED`, prints every count, and fails on any difference from the documents or on a
/// kind of boundary the games never reached. The small run requires only the kinds that each of
/// six seeds (`SEED`, 1 to 5) reached at least ten times at its size, so that a change in the
/// games alone does not fail it; the others rest on a few cases there, and only the full run
/// requires them.
fn verify(name: &str, games: u64, full: bool) {
    let base = env("NATURAL_SEED").unwrap_or(SEED);
    let games = if full { env("NATURAL_GAMES").unwrap_or(games) } else { games };
    println!("{name}: seed={base:#x} games per agent={games}");
    let mut all = Tally::default();
    for agent in [Agent::Uniform, Agent::Greedy] {
        let t = run(base, agent, games);
        t.print(&format!("{name} agent={agent:?}"));
        all.absorb(t);
    }
    all.print(&format!("{name} both agents"));
    let reached = [
        ("games", all.games, true),
        ("boundaries", all.boundaries, true),
        ("outpost_turns", all.outpost_turns, true),
        ("possessed_turns", all.possessed_turns, true),
        ("lapsed", all.lapsed, false),
        ("ends_with_turns_waiting", all.ends_with_turns_waiting, false),
        ("ties", all.ties, false),
        ("possessed_decisions", all.possessed_decisions, true),
        ("owed_draws", all.owed_draws, true),
        ("owed_after_another_turn", all.owed_after_another_turn, true),
        ("short_hands", all.short_hands, false),
    ];
    for (what, n, small) in reached {
        assert!(n > 0 || !(full || small), "{name}: no {what} in these games, so the check says nothing about them");
    }
    assert_eq!(all.wrong(), 0, "{name}: differences from the documents, printed above");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit;

    /// The size that plain `cargo test` (and so CI) runs.
    #[test]
    fn the_turn_sequence_holds_in_natural_games() {
        verify("natural", 40, false);
    }

    /// The full size. Run in release with the skill verify-turn-sequence's command.
    #[test]
    #[ignore = "the full run; see the skill verify-turn-sequence"]
    fn the_turn_sequence_holds_in_many_natural_games() {
        verify("natural full", 20_000, true);
    }

    /// P0 plays `choices` from its Action decision of turn 1 holding `hand`, each decision
    /// recorded as the oracle records it, and ends the turn. Returns the turn that follows, what
    /// stays in play for the documents (`Spec::in_play_after` on what `Tracker` read), and what
    /// the engine keeps, as Outpost, Caravan and Throne Room.
    fn stays(hand: &[CardId], choices: &[CardId]) -> (T, [u16; 3], [u16; 3]) {
        let mut g =
            kit::Game::with(&["Outpost", "Caravan", "Throne Room", "Village"], Rules { auto_single: false }, 17);
        g.arrange(Player::P0, hand, &[id::SILVER; 16], &[], &[]);
        g.action_phase();
        let mut tracker = Tracker::default();
        let mut answer = |g: &mut kit::Game, c: Choice| {
            let d = g.s.decision().expect("a decision");
            tracker.record(d.kind.asker, d.kind.step, c);
            g.step(c);
        };
        for &c in choices {
            answer(&mut g, Choice::Card(c));
        }
        while g.s.turn.number == 1 {
            let legal = g.legal();
            answer(&mut g, if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        let next = (g.s.turn.player.0, code(g.s.turn.kind));
        let want = Spec::in_play_after(0, next, &tracker.finish());
        let got = [id::OUTPOST, id::CARAVAN, id::THRONE_ROOM].map(|c| u16::from(g.count(Loc::InPlay(Player::P0), c)));
        (next, want, got)
    }

    const TR: CardId = id::THRONE_ROOM;

    /// The case of the second review of pull request 22 (natural game 17585): a Throne Room
    /// plays a Throne Room, which plays the turn's first Outpost and then a Caravan. The inner
    /// one stays once, for both; the outer one played no Duration card (seaside.md).
    #[test]
    fn an_inner_throne_room_on_the_first_outpost_and_a_caravan_stays_once() {
        let (next, want, got) =
            stays(&[TR, TR, id::OUTPOST, id::CARAVAN, id::COPPER], &[TR, TR, id::OUTPOST, id::CARAVAN]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 1, 1], [1, 1, 1]));
    }

    /// The inner Throne Room plays a second Outpost, which does not stay, and a Caravan, which
    /// does: it stays once, for the Caravan.
    #[test]
    fn an_inner_throne_room_on_a_second_outpost_and_a_caravan_stays_for_the_caravan() {
        let hand = [id::VILLAGE, id::OUTPOST, TR, TR, id::OUTPOST, id::CARAVAN];
        let (next, want, got) = stays(&hand, &[id::VILLAGE, id::OUTPOST, TR, TR, id::OUTPOST, id::CARAVAN]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 1, 1], [1, 1, 1]));
    }

    /// The inner Throne Room plays the first Outpost, then a second Outpost (it cannot choose the
    /// first again: it is in play). It stays once, for the first.
    #[test]
    fn an_inner_throne_room_on_two_outposts_stays_once() {
        let (next, want, got) =
            stays(&[TR, TR, id::OUTPOST, id::OUTPOST, id::COPPER], &[TR, TR, id::OUTPOST, id::OUTPOST]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 0, 1], [1, 0, 1]));
    }

    /// Two inner Throne Rooms, each playing one Duration card: the outer one plays the first
    /// inner one, which plays Outpost and then the second inner one, which plays a Caravan and
    /// then a Village. Both inner ones stay; the outer one does not.
    #[test]
    fn two_inner_throne_rooms_each_on_one_duration_card_both_stay() {
        let hand = [TR, TR, TR, id::OUTPOST, id::CARAVAN, id::VILLAGE];
        let (next, want, got) = stays(&hand, &[TR, TR, id::OUTPOST, TR, id::CARAVAN, id::VILLAGE]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 1, 2], [1, 1, 2]));
    }
}
