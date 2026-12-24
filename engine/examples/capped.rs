// Prints, for every game the self-check would stop at the turn cap, a record of how it got
// there: seed, kingdom, landscapes, agent, a summary of its last 50 turns and a class.
//
// `cargo run --release --example capped -- <games> <seed> <pool> <uniform|greedy|batch> [turn cap] [decision cap] [later cap]`
//
// `uniform` and `greedy` play the games of `examples/selfcheck.rs` move for move (same seeds, same agent,
// same turn cap, default 1000). `batch` plays the games of the batch check's losslessness pass
// (`examples/batch.rs check`: random play, and Greedy at every game with `g % 4 >= 2` when the pool has
// Possession), whose default stop is a turn number past 32,767 or 100,000 decisions. A decision cap of
// 0 means none. The later cap (default 10,000 for `uniform` and `greedy`, none for `batch`; 0 means
// none) is the turn each capped game is played on to, with no decision cap.
//
// `cargo run --release --example capped -- game <seed> <pool> <uniform|greedy> <game> <from turn> <to turn>` tells one
// game turn by turn instead.
//
// The first line is the scan: the games, how many finished, the lengths of the finished ones, and
// how often each card of the kingdoms was in a game and in a capped game. A record follows for
// each capped game: its class and the last 50 turns, as follows.
//
// A record covers the 50 turns before the stop (and the turn the stop falls in, when it falls in the
// middle of one: the batch check stops after a count of decisions). Classes, by a mechanical test on them:
// - `Dead`: a search from the stopping state over every legal choice and every chance outcome reaches
//   every state the game can reach (states equal by `same_apart_from_counters` counted once), at most
//   2,000, and none is over: no play ends the game.
// The other classes are the games the search did not close:
// - `A`: no player gained a card, and a Card was legal at a Buy decision: the agents chose not to end.
// - `B`: no player gained a card, and no Buy decision of the 50 turns had a Card legal.
// - `C`: cards were gained, and two turn starts of the 50 are the same state apart from the counters.
// - `D`: anything else.
// With a later cap the game is also played on to that turn, and the record says whether it ended.
//
// A player is called forced when every decision of every turn of theirs in the 50 turns had one
// legal choice; a forced player's game and every class D game print the stopping state's turn, frame
// stack and pending effects.
//
// The games run on `CHECK_THREADS` threads (default 4).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::Instant;

use dominion_engine::selfcheck::{
    self, choose, describe, glance, random_kingdom_of, random_kingdom_with, same_apart_from_counters, seeds,
    without_counters, Agent, Glance,
};
use dominion_engine::{
    Asker, CardId, Chance, Choice, Decision, DrawEvent, DrawPick, FateDeck, Legal, Phase, Player, Rng, Rules, State,
    Status,
};

/// How many turns before the stop a record covers.
const WINDOW: u16 = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Agent(Agent),
    /// The batch check's losslessness pass.
    Batch,
}

#[derive(Clone, Copy, Debug)]
struct Spec {
    pool: &'static [&'static str],
    seed: u64,
    mode: Mode,
    /// A game stops at the first decision whose turn number is past this.
    turn_cap: u16,
    /// A game stops after this many decisions answered.
    decision_cap: Option<u64>,
}

/// The agent of game `g`.
fn agent_of(spec: &Spec, g: u64) -> Agent {
    match spec.mode {
        Mode::Agent(a) => a,
        Mode::Batch if g % 4 >= 2 && spec.pool.contains(&"Possession") => Agent::Greedy,
        Mode::Batch => Agent::Uniform,
    }
}

/// The first state of game `g` and its two sources of randomness, built as the check that plays it builds them.
fn start(spec: &Spec, g: u64) -> (State, Rng, Rng) {
    let rules = Rules { auto_single: g % 2 == 0 };
    match spec.mode {
        Mode::Agent(_) => {
            let (chance_seed, agent_seed) = seeds(spec.seed, g);
            let mut chance = Rng::new(chance_seed);
            let mut pick = Rng::new(agent_seed);
            let kingdom = random_kingdom_of(&mut pick, spec.pool);
            let s = kingdom.start(rules, &mut chance).expect("a kingdom of the pool");
            (s, chance, pick)
        }
        Mode::Batch => {
            let mix = |x: u64| Rng::new(x).next_u64();
            let mut pick = Rng::new(mix(spec.seed ^ mix(g)));
            let mut chance = Rng::new(pick.next_u64());
            let kingdom = if agent_of(spec, g) == Agent::Greedy {
                random_kingdom_with(&mut pick, spec.pool, "Possession")
            } else {
                random_kingdom_of(&mut pick, spec.pool)
            };
            let s = kingdom.start(rules, &mut chance).expect("a kingdom of the pool");
            (s, chance, pick)
        }
    }
}

/// What one turn of the window shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct TurnSum {
    number: u16,
    player: usize,
    decisions: u32,
    /// Some decision of the turn had two or more legal choices.
    multi: bool,
    /// The most Cards legal at one Buy decision of the turn.
    buy_options: usize,
    /// The cards each player owns and their Debt at the turn's first decision.
    owned: [u32; Player::COUNT],
    debt_at_start: [u32; Player::COUNT],
    /// Coins, buys and each player's Debt at the turn's first Buy decision.
    at_buy: Option<(u16, u8, [u32; Player::COUNT])>,
    /// The cards in play at the turn's last decision.
    played: Vec<(CardId, u8)>,
    /// The cards each player owns more of than at the decision before, summed over the turn.
    gained: [BTreeMap<CardId, u32>; Player::COUNT],
}

/// The last turns of a game, collected while it is played.
struct Trace {
    /// The first turn number kept.
    from: u16,
    turns: Vec<TurnSum>,
    /// The turn's first state, for each turn kept.
    starts: Vec<State>,
    owned: Option<[BTreeMap<CardId, u8>; Player::COUNT]>,
}

fn owned_map(g: &Glance) -> [BTreeMap<CardId, u8>; Player::COUNT] {
    [0, 1].map(|p| g.owned[p].iter().copied().collect())
}

impl Trace {
    fn new(from: u16) -> Trace {
        Trace { from, turns: Vec::new(), starts: Vec::new(), owned: None }
    }

    /// Takes in the decision `d` of `s`, before it is answered.
    fn see(&mut self, s: &State, d: Decision, legal: &Legal) {
        let g = glance(s);
        if g.number + 1 < self.from {
            return;
        }
        self.absorb(owned_map(&g));
        if g.number < self.from {
            return;
        }
        if self.turns.last().map(|t| t.number) != Some(g.number) {
            let owned = [0, 1].map(|p| g.owned[p].iter().map(|&(_, n)| u32::from(n)).sum());
            let turn = TurnSum {
                number: g.number,
                player: g.player.index(),
                owned,
                debt_at_start: g.debt,
                ..TurnSum::default()
            };
            self.turns.push(turn);
            self.starts.push(*s);
        }
        let t = self.turns.last_mut().expect("pushed above");
        t.decisions += 1;
        t.multi |= legal.len() >= 2;
        if d.kind.asker == Asker::Turn(Phase::Buy) && d.kind.step == 0 {
            let cards = legal.as_slice().iter().filter(|c| matches!(c, Choice::Card(_))).count();
            t.buy_options = t.buy_options.max(cards);
            t.at_buy.get_or_insert((g.coins, g.buys, g.debt));
        }
        t.played = g.in_play[t.player].clone();
    }

    /// Credits the cards that came since the last decision to the turn that was last seen.
    fn absorb(&mut self, now: [BTreeMap<CardId, u8>; Player::COUNT]) {
        if let (Some(before), Some(t)) = (&self.owned, self.turns.last_mut()) {
            for p in 0..Player::COUNT {
                for (&k, &n) in &now[p] {
                    let was = before[p].get(&k).copied().unwrap_or(0);
                    if n > was {
                        *t.gained[p].entry(k).or_default() += u32::from(n - was);
                    }
                }
            }
        }
        self.owned = Some(now);
    }

    /// Takes in the state the game stopped in.
    fn finish(&mut self, s: &State) {
        self.absorb(owned_map(&glance(s)));
    }

    /// Two turn starts of the window are the same state apart from the counters.
    fn repeats(&self) -> bool {
        (0..self.starts.len())
            .any(|i| (i + 1..self.starts.len()).any(|j| same_apart_from_counters(&self.starts[i], &self.starts[j])))
    }
}

/// A chance source that answers from a list of outcomes and notes how many each question had, so
/// that a search tries every sequence of chance outcomes of a step in turn.
struct Script {
    /// Per question of the step: the outcome taken, and how many there were.
    path: Vec<(u16, u16)>,
    at: usize,
}

impl Script {
    fn take(&mut self, n: u16) -> u16 {
        if self.at == self.path.len() {
            self.path.push((0, n));
        }
        let (k, m) = self.path[self.at];
        assert_eq!(m, n, "the same state, choice and outcomes ask the same question");
        self.at += 1;
        k
    }

    /// Moves to the next sequence of outcomes; false once every sequence was tried.
    fn advance(&mut self) -> bool {
        self.at = 0;
        while let Some(last) = self.path.last_mut() {
            if last.0 + 1 < last.1 {
                last.0 += 1;
                return true;
            }
            self.path.pop();
        }
        false
    }
}

impl Chance for Script {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        let mut picks = Vec::new();
        ev.each(&mut |_, _, p| picks.push(p));
        let k = self.take(picks.len() as u16);
        picks[usize::from(k)]
    }

    fn fate(&mut self, _: FateDeck, remaining: u16) -> u8 {
        let bits: Vec<u8> = (0..16).filter(|&i| remaining >> i & 1 != 0).collect();
        bits[usize::from(self.take(bits.len() as u16))]
    }
}

/// The most states, and the most chance sequences of one step, the search tries.
const SEARCH_STATES: usize = 2_000;
const SEARCH_OUTCOMES: u32 = 10_000;

/// What the search from a state finds over every legal choice and every chance outcome.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reach {
    /// Every state the game can reach, this many, and none is over: no play ends the game.
    Closed(usize),
    /// A play that ends the game.
    Ends,
    /// More states or outcomes than the search tries: not decided.
    Open,
}

/// Calls `f` with the state after choice `c` of `s` under every sequence of chance outcomes in turn, until
/// `f` answers (that answer is returned), or the sequences run out (None), or there are more than
/// `SEARCH_OUTCOMES` of them (`Open`).
fn each_outcome(s: &State, c: Choice, f: &mut dyn FnMut(State) -> Option<Reach>) -> Option<Reach> {
    let mut script = Script { path: Vec::new(), at: 0 };
    let mut tried = 0u32;
    loop {
        let mut t = *s;
        t.step(c, &mut script).expect("a choice from the legal list");
        if let Some(found) = f(t) {
            return Some(found);
        }
        tried += 1;
        if !script.advance() {
            return None;
        }
        if tried == SEARCH_OUTCOMES {
            return Some(Reach::Open);
        }
    }
}

/// The states reachable from `from`, breadth first, each kept once up to `same_apart_from_counters`.
fn reach(from: &State) -> Reach {
    // The states to go on from, and the form each is compared in.
    let (mut seen, mut keys) = (vec![*from], vec![without_counters(from)]);
    let mut next = 0;
    while next < seen.len() {
        let s = seen[next];
        next += 1;
        for &c in s.legal().as_slice() {
            let found = each_outcome(&s, c, &mut |t| {
                if t.decision().is_none() {
                    return Some(Reach::Ends);
                }
                let key = without_counters(&t);
                if !keys.contains(&key) {
                    if seen.len() == SEARCH_STATES {
                        return Some(Reach::Open);
                    }
                    seen.push(t);
                    keys.push(key);
                }
                None
            });
            if let Some(r) = found {
                return r;
            }
        }
    }
    Reach::Closed(seen.len())
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Class {
    Dead,
    A,
    B,
    C,
    D,
}

/// The class of a game from the search from its stop and its last turns, by the tests in the head comment.
fn classify(turns: &[TurnSum], repeats: bool, reach: Reach) -> Class {
    if matches!(reach, Reach::Closed(_)) {
        return Class::Dead;
    }
    let gained = turns.iter().any(|t| t.gained.iter().any(|m| !m.is_empty()));
    let buy_legal = turns.iter().any(|t| t.buy_options > 0);
    match (gained, buy_legal, repeats) {
        (false, true, _) => Class::A,
        (false, false, _) => Class::B,
        (true, _, true) => Class::C,
        (true, _, false) => Class::D,
    }
}

/// Whether player `p` had one legal choice at every decision of every turn of theirs.
fn forced(turns: &[TurnSum], p: usize) -> bool {
    let mine: Vec<&TurnSum> = turns.iter().filter(|t| t.player == p).collect();
    !mine.is_empty() && mine.iter().all(|t| !t.multi)
}

fn names(list: impl IntoIterator<Item = (CardId, u32)>) -> String {
    let parts: Vec<String> = list.into_iter().map(|(k, n)| format!("{}:{n}", k.name())).collect();
    format!("{{{}}}", parts.join(" "))
}

/// A player's line for the window: the turns that are theirs, and the cards that came to them.
fn player_line(turns: &[TurnSum], p: usize) -> String {
    let mine: Vec<&TurnSum> = turns.iter().filter(|t| t.player == p).collect();
    let mut gained: BTreeMap<CardId, u32> = BTreeMap::new();
    let mut played: BTreeMap<CardId, u32> = BTreeMap::new();
    for t in turns {
        for (&k, &n) in &t.gained[p] {
            *gained.entry(k).or_default() += n;
        }
    }
    for t in &mine {
        for &(k, n) in &t.played {
            *played.entry(k).or_default() += u32::from(n);
        }
    }
    let seen: Vec<(u16, u8, u32)> = mine.iter().filter_map(|t| t.at_buy.map(|(c, b, d)| (c, b, d[p]))).collect();
    let range = |f: fn(&(u16, u8, u32)) -> u32| match (seen.iter().map(f).min(), seen.iter().map(f).max()) {
        (Some(lo), Some(hi)) => format!("{lo}..{hi}"),
        _ => "none".to_string(),
    };
    let buy_turns = mine.iter().filter(|t| t.buy_options > 0).count();
    let multi = mine.iter().filter(|t| t.multi).count();
    format!(
        "  P{p} turns={} multi_turns={multi} buy_legal_turns={buy_turns} coins={} buys={} debt={} gained={} played={}",
        mine.len(),
        range(|x| u32::from(x.0)),
        range(|x| u32::from(x.1)),
        range(|x| x.2),
        names(gained),
        names(played),
    )
}

/// One turn on a line, for a game told turn by turn.
fn turn_line(t: &TurnSum) -> String {
    let at_buy = match t.at_buy {
        Some((coins, buys, debt)) => format!("coins={coins} buys={buys} debt={debt:?}"),
        None => "no buy decision".to_string(),
    };
    let gained: Vec<String> = (0..Player::COUNT)
        .filter(|&p| !t.gained[p].is_empty())
        .map(|p| format!("P{p}{}", names(t.gained[p].iter().map(|(&k, &n)| (k, n)))))
        .collect();
    let played: Vec<(CardId, u32)> = t.played.iter().map(|&(k, n)| (k, u32::from(n))).collect();
    format!(
        "turn {} P{} owns={:?} debt={:?} decisions={} multi={} {at_buy} buy_options={} played={} gained={}",
        t.number,
        t.player,
        t.owned,
        t.debt_at_start,
        t.decisions,
        t.multi,
        t.buy_options,
        names(played),
        gained.join(" "),
    )
}

/// What the scan of one game keeps.
#[derive(Clone, Debug)]
enum End {
    Finished(u16),
    /// Stopped at a decision of this turn number.
    Capped(u16),
}

/// Plays game `g` to its end or its stop. With a window start, the game's last turns are traced.
fn play(spec: &Spec, g: u64, from: Option<u16>) -> (End, State, Option<Trace>) {
    let agent = agent_of(spec, g);
    let (mut s, mut chance, mut pick) = start(spec, g);
    let mut trace = from.map(Trace::new);
    let mut answered = 0u64;
    let end = loop {
        let Some(d) = s.decision() else {
            match s.status() {
                Status::Over(r) => break End::Finished(r.turns),
                Status::Decide(_) => unreachable!("a game without a decision is over"),
            }
        };
        let number = selfcheck::turn_number(&s);
        if number > spec.turn_cap || spec.decision_cap == Some(answered) {
            break End::Capped(number);
        }
        let legal = s.legal();
        if let Some(t) = trace.as_mut() {
            t.see(&s, d, &legal);
        }
        let c = choose(agent, d, &legal, &mut pick);
        s.step(c, &mut chance).expect("a choice from the legal list");
        answered += 1;
    };
    if let Some(t) = trace.as_mut() {
        t.finish(&s);
    }
    (end, s, trace)
}

#[derive(Default)]
struct Scan {
    games: u64,
    finished: Vec<u16>,
    capped: Vec<(u64, u16)>,
    /// Per card: games with it, capped games with it.
    cards: BTreeMap<&'static str, (u64, u64)>,
    /// The same for a few groups of games, named by `group`.
    groups: BTreeMap<String, (u64, u64)>,
}

fn scan_range(spec: &Spec, games: u64, part: u64, parts: u64) -> Scan {
    let mut out = Scan::default();
    let mut g = part;
    while g < games {
        let (s0, _, _) = start(spec, g);
        let names = card_names(&glance(&s0));
        let (end, _, _) = play(spec, g, None);
        out.games += 1;
        let capped = matches!(end, End::Capped(_));
        match end {
            End::Finished(n) => out.finished.push(n),
            End::Capped(n) => out.capped.push((g, n)),
        }
        for n in names {
            let e = out.cards.entry(n).or_default();
            e.0 += 1;
            e.1 += u64::from(capped);
        }
        let e = out.groups.entry(group(&glance(&s0))).or_default();
        e.0 += 1;
        e.1 += u64::from(capped);
        g += parts;
    }
    out
}

const BASIC: [&str; 7] = ["Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse"];

/// The names of the kingdom cards and landscapes of a game, each once.
fn card_names(g: &Glance) -> Vec<&'static str> {
    let all = g.supply.iter().map(|&(k, _, _)| k.name()).chain(g.landscapes.iter().map(|k| k.name()));
    let mut v: Vec<&'static str> = Vec::new();
    for n in all.chain(g.mouse.map(|k| k.name())).filter(|n| !BASIC.contains(n)) {
        if !v.contains(&n) {
            v.push(n);
        }
    }
    v
}

/// The group of a game by whether Overlord (it costs Debt and no coin) and Chapel (a kingdom pile,
/// or the card Way of the Mouse sets aside) are in it.
fn group(g: &Glance) -> String {
    let has = |name: &str| g.supply.iter().any(|&(k, n, _)| k.name() == name && n > 0);
    let chapel = if has("Chapel") {
        "a Chapel pile"
    } else if g.mouse.is_some_and(|k| k.name() == "Chapel") {
        "Chapel by the Mouse"
    } else {
        "no Chapel"
    };
    format!("{} and {chapel}", if has("Overlord") { "Overlord" } else { "no Overlord" })
}

fn threads() -> u64 {
    std::env::var("CHECK_THREADS").ok().and_then(|v| v.trim().parse().ok()).filter(|&n| n > 0).unwrap_or(4)
}

/// Runs `work` on `threads()` workers with the stack the engine's checks give theirs.
fn parallel<T: Send>(work: impl Fn(u64, u64) -> T + Sync) -> Vec<T> {
    let n = threads();
    std::thread::scope(|sc| {
        let handles: Vec<_> = (0..n)
            .map(|part| {
                let work = &work;
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn_scoped(sc, move || work(part, n))
                    .expect("a worker thread")
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("a worker that does not panic")).collect()
    })
}

/// The value at quantile `q` (0 to 1) of a sorted list: the smallest one that at least `q` of the list is at most.
fn quantile(sorted: &[u16], q: f64) -> u16 {
    let rank = ((q * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    sorted[rank - 1]
}

fn scan_line(spec: &Spec, scan: &Scan) -> String {
    let mut lengths = scan.finished.clone();
    lengths.sort_unstable();
    let mut s = format!(
        "scan mode={:?} pool={} games={} seed={} turn_cap={} decision_cap={:?} finished={} capped={}",
        spec.mode,
        spec.pool.len(),
        scan.games,
        spec.seed,
        spec.turn_cap,
        spec.decision_cap,
        lengths.len(),
        scan.capped.len(),
    );
    if !lengths.is_empty() {
        let mean = lengths.iter().map(|&n| n as f64).sum::<f64>() / lengths.len() as f64;
        write!(
            s,
            "\nlengths finished min={} p50={} p90={} p99={} p99.9={} p99.99={} max={} mean={mean:.1}",
            lengths[0],
            quantile(&lengths, 0.5),
            quantile(&lengths, 0.9),
            quantile(&lengths, 0.99),
            quantile(&lengths, 0.999),
            quantile(&lengths, 0.9999),
            lengths[lengths.len() - 1],
        )
        .expect("a string");
    }
    s.push_str("\ngroups (games capped_games share_of_capped)");
    for (name, (all, cap)) in &scan.groups {
        write!(s, "\n  {name}: {all} {cap} {:.5}", *cap as f64 / *all as f64).expect("a string");
    }
    let mut table: Vec<(&&str, &(u64, u64))> = scan.cards.iter().filter(|(_, c)| c.1 > 0).collect();
    table.sort_by(|a, b| (b.1 .1 * a.1 .0).cmp(&(a.1 .1 * b.1 .0)).then(a.0.cmp(b.0)));
    s.push_str("\ncards (name games_with capped_with share_of_capped)");
    for (n, (all, cap)) in table {
        write!(s, "\n  {n} {all} {cap} {:.4}", *cap as f64 / *all as f64).expect("a string");
    }
    s
}

/// What the record of a capped game gives the summary.
struct Kept {
    class: Class,
    repeats: bool,
    /// With a later cap: whether the game ended by it.
    ended_later: Option<bool>,
    text: String,
}

/// The record of capped game `g`; with `later`, the game is also played on to that turn.
fn record(spec: &Spec, g: u64, stop: u16, later: Option<u16>) -> Kept {
    let (s0, _, _) = start(spec, g);
    let g0 = glance(&s0);
    let from = stop.saturating_sub(WINDOW).max(1);
    let (end, last, trace) = play(spec, g, Some(from));
    assert!(matches!(end, End::Capped(n) if n == stop), "game {g} replays to the same stop");
    let trace = trace.expect("a trace was asked for");
    let repeats = trace.repeats();
    let reached = reach(&last);
    let class = classify(&trace.turns, repeats, reached);
    let later_end = later.map(|cap| {
        let (end, _, _) = play(&Spec { turn_cap: cap, decision_cap: None, ..*spec }, g, None);
        match end {
            End::Finished(n) => Some(n),
            End::Capped(_) => None,
        }
    });
    assert!(
        class != Class::Dead || !matches!(later_end, Some(Some(_))),
        "game {g}: the search found no play that ends it, and it ended"
    );
    let (chance_seed, agent_seed) = seeds(spec.seed, g);
    let kingdom = card_names(&g0);
    let mut out = String::new();
    writeln!(
        out,
        "capped game={g} agent={:?} pool={} seed={} chance_seed={chance_seed} agent_seed={agent_seed} auto_single={} stop_turn={stop} class={class:?} exact_repeat={repeats} search={reached:?}",
        agent_of(spec, g),
        spec.pool.len(),
        spec.seed,
        g % 2 == 0,
    )
    .expect("a string");
    if let (Some(cap), Some(end)) = (later, later_end) {
        let said = end.map_or_else(|| "no".to_string(), |n| format!("turn {n}"));
        writeln!(out, "  played on to turn {cap}: ended {said}").expect("a string");
    }
    writeln!(out, "  kingdom+landscapes: {}", kingdom.join(", ")).expect("a string");
    writeln!(
        out,
        "  landscapes: {:?} mouse: {:?}",
        g0.landscapes.iter().map(|k| k.name()).collect::<Vec<_>>(),
        g0.mouse.map(|k| k.name())
    )
    .expect("a string");
    let numbers = match (trace.turns.first(), trace.turns.last()) {
        (Some(a), Some(b)) => format!("{}..{}", a.number, b.number),
        _ => "none".to_string(),
    };
    writeln!(out, "  window turns {numbers} ({} turns)", trace.turns.len()).expect("a string");
    for p in 0..Player::COUNT {
        let mark = if forced(&trace.turns, p) { " FORCED" } else { "" };
        writeln!(out, "{}{mark}", player_line(&trace.turns, p)).expect("a string");
    }
    let end = glance(&last);
    let piles: Vec<String> = end
        .supply
        .iter()
        .map(|&(k, n, c)| {
            let debt = if c.debt > 0 { format!("+{}debt", c.debt) } else { String::new() };
            format!("{}:{n}(cost {}{debt})", k.name(), c.coins)
        })
        .collect();
    writeln!(out, "  end supply: {}", piles.join(" ")).expect("a string");
    for p in 0..Player::COUNT {
        let owned = names(end.owned[p].iter().map(|&(k, n)| (k, u32::from(n))));
        let z = end.sizes[p];
        writeln!(
            out,
            "  end P{p} owns {owned} debt={} hand={} deck={} discard={} in_play={} tavern={}",
            end.debt[p], z[0], z[1], z[2], z[3], z[4]
        )
        .expect("a string");
    }
    if class == Class::D || (0..Player::COUNT).any(|p| forced(&trace.turns, p)) {
        writeln!(out, "  stop state: {}", shorten(&describe(&last))).expect("a string");
    }
    Kept { class, repeats, ended_later: later_end.map(|e| e.is_some()), text: out }
}

/// The text of `describe` with the empty slots of the stack dropped and every line cut at 600 characters.
fn shorten(text: &str) -> String {
    let lines: Vec<String> = text
        .replace("Engine(Idle), ", "")
        .lines()
        .map(|l| if l.len() > 600 { format!("{}...", l.chars().take(600).collect::<String>()) } else { l.to_string() })
        .collect();
    lines.join("\n    ")
}

/// `capped game <seed> <pool> <uniform|greedy> <game> <from turn> <to turn>`: one game told turn by turn.
fn story(args: &[String]) -> ExitCode {
    let num = |i: usize| -> u64 { args.get(i).expect("seven arguments").parse().expect("numbers only") };
    let pool = selfcheck::pool(num(2) as usize).expect("a pool of 26, 29 to 37");
    let agent = match args[3].as_str() {
        "uniform" => Agent::Uniform,
        "greedy" => Agent::Greedy,
        other => panic!("an agent uniform or greedy, not {other}"),
    };
    let (g, from, to) = (num(4), u16::try_from(num(5)).expect("a turn"), u16::try_from(num(6)).expect("a turn"));
    let spec = Spec { pool, seed: num(1), mode: Mode::Agent(agent), turn_cap: to, decision_cap: None };
    let (s0, _, _) = start(&spec, g);
    let g0 = glance(&s0);
    println!("game={g} agent={agent:?} pool={} kingdom+landscapes: {}", pool.len(), card_names(&g0).join(", "));
    let (_, _, trace) = play(&spec, g, Some(from));
    for t in &trace.expect("a trace").turns {
        println!("{}", turn_line(t));
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("game") {
        return story(&args);
    }
    if args.len() < 4 {
        eprintln!("capped <games> <seed> <pool> <uniform|greedy|batch> [turn cap] [decision cap]");
        return ExitCode::FAILURE;
    }
    let num = |i: usize| -> Option<u64> { args.get(i).map(|a| a.parse().expect("numbers only")) };
    let games = num(0).expect("games");
    let pool = selfcheck::pool(num(2).expect("pool") as usize).expect("a pool of 26, 29 to 37");
    let mode = match args[3].as_str() {
        "uniform" => Mode::Agent(Agent::Uniform),
        "greedy" => Mode::Agent(Agent::Greedy),
        "batch" => Mode::Batch,
        other => panic!("an agent uniform, greedy or batch, not {other}"),
    };
    let (default_turns, default_decisions) = if mode == Mode::Batch { (32_767, 100_000) } else { (1000, 0) };
    let turn_cap = u16::try_from(num(4).unwrap_or(default_turns)).expect("a turn cap below 65536");
    let decision_cap = Some(num(5).unwrap_or(default_decisions)).filter(|&n| n > 0);
    let spec = Spec { pool, seed: num(1).expect("seed"), mode, turn_cap, decision_cap };
    let default_later = if mode == Mode::Batch { 0 } else { 10_000 };
    let later = Some(u16::try_from(num(6).unwrap_or(default_later)).expect("a later cap below 65536"))
        .filter(|&n| n > turn_cap);
    let t = Instant::now();
    let mut scan = Scan::default();
    for part in parallel(|part, parts| scan_range(&spec, games, part, parts)) {
        scan.games += part.games;
        scan.finished.extend(part.finished);
        scan.capped.extend(part.capped);
        for (k, (a, c)) in part.cards {
            let e = scan.cards.entry(k).or_default();
            e.0 += a;
            e.1 += c;
        }
        for (k, (a, c)) in part.groups {
            let e = scan.groups.entry(k).or_default();
            e.0 += a;
            e.1 += c;
        }
    }
    scan.capped.sort_unstable();
    println!("{}", scan_line(&spec, &scan));
    println!("scan seconds {:.2}", t.elapsed().as_secs_f64());
    let list = scan.capped.clone();
    let mut records: Vec<(u64, Kept)> = parallel(|part, parts| {
        list.iter()
            .enumerate()
            .filter(|(i, _)| *i as u64 % parts == part)
            .map(|(_, &(g, stop))| (g, record(&spec, g, stop, later)))
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    records.sort_by_key(|r| r.0);
    // Per class: games, games with an exact repeat, games that ended by the later cap.
    let mut counts: BTreeMap<Class, (u64, u64, u64)> = BTreeMap::new();
    for (_, kept) in &records {
        let e = counts.entry(kept.class).or_default();
        e.0 += 1;
        e.1 += u64::from(kept.repeats);
        e.2 += u64::from(kept.ended_later == Some(true));
        print!("{}", kept.text);
    }
    println!(
        "classes {:?} of {} capped games",
        counts.iter().map(|(c, n)| (c, n.0)).collect::<BTreeMap<_, _>>(),
        records.len()
    );
    println!("exact_repeat {:?}", counts.iter().map(|(c, n)| (c, n.1)).collect::<BTreeMap<_, _>>());
    if let Some(cap) = later {
        println!("ended_by_{cap} {:?}", counts.iter().map(|(c, n)| (c, n.2)).collect::<BTreeMap<_, _>>());
    }
    println!("seconds {:.2}", t.elapsed().as_secs_f64());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use dominion_engine::selfcheck::{run, Config, EVENT_POOL, WAY_POOL};

    fn turn(number: u16, player: usize) -> TurnSum {
        TurnSum { number, player, decisions: 3, multi: true, ..TurnSum::default() }
    }

    fn silver() -> CardId {
        CardId::by_name("Silver").expect("a card")
    }

    #[test]
    fn a_window_where_nobody_gains_but_a_card_was_legal_is_class_a_and_without_a_legal_card_class_b() {
        let mut turns = vec![turn(1, 0), turn(2, 1)];
        turns[1].buy_options = 3;
        assert_eq!(classify(&turns, false, Reach::Open), Class::A);
        assert_eq!(classify(&turns, true, Reach::Open), Class::A, "a repeat does not move a game out of class A");
        turns[1].buy_options = 0;
        assert_eq!(classify(&turns, false, Reach::Open), Class::B);
        assert_eq!(classify(&turns, false, Reach::Ends), Class::B);
        assert_eq!(classify(&turns, true, Reach::Closed(3)), Class::Dead, "a closed search decides the class");
    }

    #[test]
    fn a_window_with_a_gain_is_class_c_when_a_state_repeats_and_class_d_when_not() {
        let mut turns = vec![turn(1, 0), turn(2, 1)];
        turns[0].gained[1].insert(silver(), 1);
        assert_eq!(classify(&turns, true, Reach::Open), Class::C);
        assert_eq!(classify(&turns, false, Reach::Open), Class::D);
        assert_eq!(classify(&turns, false, Reach::Closed(9)), Class::Dead);
    }

    /// Pool 34, Greedy, seed 1, as `capped 20000 1 34 greedy` plays it: in game 1638 one player ends
    /// with one Ratcatcher, the other with one Merchant, both with Debt; in game 4258 one player holds one Overlord, which it can play as an Action that gives coins, and the game ends at turn 1,303.
    fn way_greedy(turn_cap: u16) -> Spec {
        Spec { pool: &WAY_POOL, seed: 1, mode: Mode::Agent(Agent::Greedy), turn_cap, decision_cap: None }
    }

    #[test]
    fn turn_starts_of_a_replayed_game_that_loops_compare_equal_apart_from_the_counters_and_real_changes_do_not() {
        let trace = play(&way_greedy(1000), 1638, Some(951)).2.expect("a trace");
        assert!(trace.repeats(), "game 1638 loops in its last turns");
        let s = &trace.starts;
        let same: Vec<(usize, usize)> = (0..s.len())
            .flat_map(|i| (i + 1..s.len()).map(move |j| (i, j)))
            .filter(|&(i, j)| same_apart_from_counters(&s[i], &s[j]))
            .collect();
        for &(i, j) in &same {
            assert_ne!(selfcheck::turn_number(&s[i]), selfcheck::turn_number(&s[j]), "only the counters differ");
        }
        assert!(!same_apart_from_counters(&s[0], &s[1]), "two turn starts in a row are different players' turns");
        // Early in the same game cards are bought and trashed: a player's turn starts with different
        // numbers of cards owned are different states.
        let early = play(&way_greedy(30), 1638, Some(1)).2.expect("a trace");
        let pairs: Vec<(usize, usize)> = (0..early.turns.len())
            .flat_map(|i| (i + 1..early.turns.len()).map(move |j| (i, j)))
            .filter(|&(i, j)| {
                let (a, b) = (&early.turns[i], &early.turns[j]);
                a.player == b.player && a.owned != b.owned
            })
            .collect();
        assert!(!pairs.is_empty());
        assert!(pairs.iter().all(|&(i, j)| !same_apart_from_counters(&early.starts[i], &early.starts[j])));
    }

    #[test]
    fn the_search_closes_on_a_game_no_play_can_end_and_not_on_one_that_ends_after_the_cap() {
        let (end, last, _) = play(&way_greedy(1000), 1638, None);
        assert!(matches!(end, End::Capped(1001)));
        assert!(matches!(reach(&last), Reach::Closed(_)), "{:?}", reach(&last));
        let (end, last, _) = play(&way_greedy(1000), 4258, None);
        assert!(matches!(end, End::Capped(_)));
        assert!(!matches!(reach(&last), Reach::Closed(_)));
        assert!(matches!(play(&way_greedy(10_000), 4258, None).0, End::Finished(1303)));
    }

    /// The states a step of `c` from `s` reaches under random chance, each once up to the counters.
    fn sampled_outcomes(s: &State, c: Choice, runs: u64) -> Vec<State> {
        let mut found: Vec<State> = Vec::new();
        for run in 0..runs {
            let mut t = *s;
            t.step(c, &mut Rng::new(run)).expect("a choice from the legal list");
            let key = without_counters(&t);
            if !found.contains(&key) {
                found.push(key);
            }
        }
        found
    }

    /// The states random play from `from` meets, each once up to the counters; None if some play ends the game.
    fn met_by_random_play(from: &State, runs: u64, steps: usize) -> Option<usize> {
        let mut met = vec![without_counters(from)];
        for run in 0..runs {
            let (mut chance, mut pick) = (Rng::new(run), Rng::new(!run));
            let mut s = *from;
            for _ in 0..steps {
                let d = s.decision()?;
                let c = choose(Agent::Uniform, d, &s.legal(), &mut pick);
                s.step(c, &mut chance).expect("a choice from the legal list");
                let key = without_counters(&s);
                if !met.contains(&key) {
                    met.push(key);
                }
            }
        }
        Some(met.len())
    }

    #[test]
    fn a_step_is_tried_under_every_chance_outcome_that_random_chance_reaches() {
        let spec = way_greedy(1000);
        let (mut s, mut chance, mut pick) = start(&spec, 1638);
        let mut with_a_draw = 0;
        for _ in 0..40 {
            let Some(d) = s.decision() else { break };
            let legal = s.legal();
            for &c in legal.as_slice() {
                let mut tried: Vec<State> = Vec::new();
                let rest = each_outcome(&s, c, &mut |t| {
                    let key = without_counters(&t);
                    if !tried.contains(&key) {
                        tried.push(key);
                    }
                    None
                });
                assert_eq!(rest, None, "a step of a few outcomes is tried to its end");
                let sampled = sampled_outcomes(&s, c, 400);
                assert!(
                    sampled.iter().all(|k| tried.contains(k)),
                    "an outcome that random chance reaches was not tried"
                );
                with_a_draw += usize::from(tried.len() > 1);
            }
            let c = choose(Agent::Greedy, d, &legal, &mut pick);
            s.step(c, &mut chance).expect("a choice from the legal list");
        }
        assert!(with_a_draw > 0, "some step of the game has more than one outcome");
    }

    #[test]
    fn the_closed_set_holds_every_state_random_play_meets_and_a_play_through_the_last_legal_choice_is_found() {
        let (_, last, _) = play(&way_greedy(1000), 1638, None);
        assert_eq!(reach(&last), Reach::Closed(met_by_random_play(&last, 200, 200).expect("no play ends")));
        let (end, last, _) = play(&way_greedy(1000), 11825, None);
        assert!(matches!(end, End::Capped(_)));
        assert_eq!(reach(&last), Reach::Ends, "the only way to end the game is the last legal choice of a state");
        assert!(matches!(play(&way_greedy(10_000), 11825, None).0, End::Finished(1492)));
    }

    #[test]
    fn a_player_is_forced_when_no_decision_of_theirs_had_two_legal_choices() {
        let mut turns = vec![turn(1, 0), turn(2, 1), turn(3, 0), turn(4, 1)];
        assert!(!forced(&turns, 0) && !forced(&turns, 1));
        turns[0].multi = false;
        assert!(!forced(&turns, 0), "one turn of theirs with a choice is enough");
        turns[2].multi = false;
        assert!(forced(&turns, 0) && !forced(&turns, 1));
        assert!(!forced(&turns[..1], 1), "a player with no turn in the window is not forced");
    }

    #[test]
    fn a_quantile_is_the_smallest_length_that_the_share_of_games_is_at_most() {
        let lengths: Vec<u16> = (1..=1000).collect();
        assert_eq!(quantile(&lengths, 0.5), 500);
        assert_eq!(quantile(&lengths, 0.99), 990);
        assert_eq!(quantile(&lengths, 0.999), 999);
        assert_eq!(quantile(&lengths, 1.0), 1000);
        assert_eq!(quantile(&lengths, 0.0), 1);
        assert_eq!(quantile(&[7], 0.999), 7);
    }

    #[test]
    fn a_player_line_counts_the_turns_the_buys_and_the_gains_of_the_player() {
        let mut turns = vec![turn(1, 0), turn(2, 1), turn(3, 0)];
        turns[0].at_buy = Some((4, 1, [0, 2]));
        turns[2].at_buy = Some((6, 2, [1, 2]));
        turns[2].buy_options = 2;
        turns[2].multi = false;
        turns[0].gained[0].insert(silver(), 1);
        turns[1].gained[0].insert(silver(), 2);
        turns[0].played = vec![(silver(), 2)];
        turns[2].played = vec![(silver(), 3)];
        assert_eq!(
            player_line(&turns, 0),
            "  P0 turns=2 multi_turns=1 buy_legal_turns=1 coins=4..6 buys=1..2 debt=0..1 gained={Silver:3} played={Silver:5}"
        );
        turns[0].owned = [1, 5];
        turns[0].debt_at_start = [0, 2];
        assert_eq!(
            turn_line(&turns[0]),
            "turn 1 P0 owns=[1, 5] debt=[0, 2] decisions=3 multi=true coins=4 buys=1 debt=[0, 2] buy_options=0 played={Silver:2} gained=P0{Silver:1}"
        );
        assert_eq!(
            player_line(&turns, 1),
            "  P1 turns=1 multi_turns=1 buy_legal_turns=0 coins=none buys=none debt=none gained={} played={}"
        );
    }

    #[test]
    fn a_long_description_is_cut_and_its_empty_stack_slots_dropped() {
        let text = format!("turn {}\nstack [A, {}]", "x".repeat(900), "Engine(Idle), ".repeat(100));
        let short = shorten(&text);
        let lines: Vec<&str> = short.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].len() < 700 && lines[0].ends_with("..."));
        assert_eq!(lines[1].trim(), "stack [A, ]");
    }

    /// The scan stops the games the self-check stops, in the same number, with each agent: the
    /// games are played again move for move.
    #[test]
    fn the_scan_caps_the_games_the_selfcheck_caps() {
        // The caps sit near the middle of each agent's game lengths, so that some games are capped and some end.
        for (agent, pool, turn_cap) in [
            (Agent::Uniform, &WAY_POOL[..], 120),
            (Agent::Greedy, &WAY_POOL[..], 70),
            (Agent::Greedy, &EVENT_POOL[..], 70),
        ] {
            let (games, seed) = (150, 7);
            let spec = Spec { pool, seed, mode: Mode::Agent(agent), turn_cap, decision_cap: None };
            let scan = scan_range(&spec, games, 0, 1);
            let report = run(&Config { games, seed, agent, turn_cap, pool });
            assert_eq!(scan.capped.len() as u64, report.capped, "{agent:?} pool {}", pool.len());
            assert!(report.capped > 0 && report.capped < games, "the test caps some games and not all: {report}");
            assert_eq!(scan.games, games);
            // One step runs at most two turns (rule A1): a game stops at the turn past the cap or the one after.
            assert!(scan.capped.iter().all(|&(_, stop)| (turn_cap + 1..=turn_cap + 2).contains(&stop)));
        }
    }

    #[test]
    fn splitting_the_games_over_workers_scans_the_same_games() {
        let spec =
            Spec { pool: &WAY_POOL, seed: 3, mode: Mode::Agent(Agent::Greedy), turn_cap: 40, decision_cap: None };
        let whole = scan_range(&spec, 90, 0, 1);
        let mut capped: Vec<_> = (0..3).flat_map(|part| scan_range(&spec, 90, part, 3).capped).collect();
        capped.sort_unstable();
        assert_eq!(capped, whole.capped);
    }

    #[test]
    fn a_record_covers_the_turns_before_the_stop_and_counts_the_gains() {
        let spec =
            Spec { pool: &WAY_POOL, seed: 7, mode: Mode::Agent(Agent::Greedy), turn_cap: 40, decision_cap: None };
        let scan = scan_range(&spec, 150, 0, 1);
        // A game with every decision asked (an odd game), so that each turn of the window has a record.
        let &(g, stop) = scan.capped.iter().find(|&&(g, stop)| g % 2 == 1 && stop == 41).expect("a capped game");
        let Kept { class, text, .. } = record(&spec, g, stop, None);
        assert!(text.starts_with(&format!("capped game={g} agent=Greedy pool=34 seed=7 ")), "{text}");
        assert!(text.contains(&format!("stop_turn={stop} class={class:?}")), "{text}");
        assert!(text.contains("window turns 1..40 (40 turns)"), "{text}");
        // The trace of the whole game: what each player gained is at least what they own beyond the start.
        let (s0, _, _) = start(&spec, g);
        let (_, last, trace) = play(&spec, g, Some(1));
        let (first, end) = (owned_map(&glance(&s0)), owned_map(&glance(&last)));
        let trace = trace.expect("a trace");
        assert_eq!(trace.turns.len(), 40);
        for p in 0..Player::COUNT {
            for (&k, &n) in &end[p] {
                let gained: u32 = trace.turns.iter().map(|t| t.gained[p].get(&k).copied().unwrap_or(0)).sum();
                let was = u32::from(first[p].get(&k).copied().unwrap_or(0));
                assert!(
                    gained + was >= u32::from(n),
                    "player {p} owns {n} of {} and gained {gained} from {was}",
                    k.name()
                );
            }
        }
    }

    #[test]
    fn a_game_that_ends_before_the_cap_is_not_a_capped_game() {
        let spec =
            Spec { pool: &WAY_POOL, seed: 7, mode: Mode::Agent(Agent::Uniform), turn_cap: 1000, decision_cap: None };
        let (end, _, _) = play(&spec, 0, None);
        assert!(matches!(end, End::Finished(n) if n > 0 && n < 1000));
    }

    #[test]
    fn the_batch_mode_stops_after_its_decisions_and_the_scan_line_names_the_counts() {
        let spec = Spec { pool: &EVENT_POOL, seed: 1, mode: Mode::Batch, turn_cap: 32_767, decision_cap: Some(60) };
        let scan = scan_range(&spec, 8, 0, 1);
        assert_eq!(scan.games, 8);
        assert_eq!(scan.capped.len(), 8, "no game ends in 60 decisions");
        assert_eq!(agent_of(&spec, 2), Agent::Greedy);
        assert_eq!(agent_of(&spec, 1), Agent::Uniform);
        let line = scan_line(&spec, &scan);
        assert!(
            line.starts_with(
                "scan mode=Batch pool=35 games=8 seed=1 turn_cap=32767 decision_cap=Some(60) finished=0 capped=8"
            ),
            "{line}"
        );
        let text = record(&spec, 0, scan.capped[0].1, None).text;
        assert!(text.contains("window turns 1.."), "{text}");
    }
}
