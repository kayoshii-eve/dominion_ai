//! Speed of the engine, measured, not optimised (docs/design/speed.md).
//!
//! ```text
//! cargo run --release --locked --example speed -- play  <pool> <games> <threads> <seed>
//! cargo run --release --locked --example speed -- state <pool> <positions> <stride> <seed>
//! cargo run --release --locked --example speed -- soak  <pool> <seconds> <threads> <seed>
//! ```
//!
//! `pool` is the number of kingdom cards the kingdoms are drawn from, as for the self-check
//! (`selfcheck::pool`): 26 for the base set alone, up to `KINGDOM_CARDS.len()` for
//! the 33 kingdom cards that ran before Pooka, and 0 for every card setup accepts.
//! Each game draws ten of them (`selfcheck::random_kingdom_of`), the way the self-check does, and
//! both players choose uniformly among their legal choices (`selfcheck::choose` with
//! `Agent::Uniform`), with `Rules::default()`. No invariant check runs.
//!
//! `play` plays `games` complete games on `threads` threads, game `g` always on thread
//! `g % threads` with seeds that depend on `g` alone, so the games, the decisions and the games
//! that reach their end do not depend on the thread count. It prints one line; every run is one
//! line, and the repeats are the caller's (the load gate runs before each).
//!
//! `state` plays games on one thread until it holds `positions` decisions, one in every
//! `stride` decisions, and times at each one, over repeats of the same position, the copy of the
//! whole state, the copy into a state already there (`clone_from`), `legal()`, one `step` (the time of copy and step, less the copy), and the parts
//! of one observation row: `observe`, `encode`, and `actor_row` (observation, encoding and mask,
//! the call every `VecEnv` row goes through). One figure per position is the mean over its
//! repeats, so the quantiles are over positions, not over single calls, which are too
//! short to time one by one.
//!
//! `soak` plays games on `threads` threads until `seconds` have passed, one thread each, for a
//! profiler to sample a steady run.

use std::hint::black_box;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use dominion_engine::encode::{self, Kinds};
use dominion_engine::selfcheck::{self, choose, random_kingdom_of, Agent};
use dominion_engine::{actor_row, Choice, Observation, Player, Rng, Rules, State};

/// Decisions after which a game is counted as capped and abandoned.
const DECISION_CAP: u64 = 200_000;

/// `state` takes no position of a game past this decision.
const POSITIONS_FROM_A_GAME: u64 = 10_000;

/// What the games of one thread did.
#[derive(Default, Clone, Copy)]
struct Tally {
    games: u64,
    ended: u64,
    decisions: u64,
    fewest: u64,
    most: u64,
    /// Time spent in the games that reached the end, and the decisions of those games.
    ended_nanos: u128,
    ended_decisions: u64,
}

impl Tally {
    fn add(&mut self, game: &Tally) {
        self.fewest = if self.games == 0 { game.fewest } else { self.fewest.min(game.fewest) };
        self.games += game.games;
        self.ended += game.ended;
        self.decisions += game.decisions;
        self.most = self.most.max(game.most);
        self.ended_nanos += game.ended_nanos;
        self.ended_decisions += game.ended_decisions;
    }
}

fn seeds(seed: u64, g: u64) -> (u64, u64) {
    let mut r = Rng::new(seed ^ g.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    (r.next_u64(), r.next_u64())
}

/// One complete game; `Tally` of one game.
fn game(pool: &[&str], seed: u64, g: u64) -> Tally {
    let start = Instant::now();
    let (chance_seed, agent_seed) = seeds(seed, g);
    let mut chance = Rng::new(chance_seed);
    let mut agent = Rng::new(agent_seed);
    let kingdom = random_kingdom_of(&mut agent, pool);
    let mut s = kingdom.start(Rules::default(), &mut chance).expect("a kingdom of cards the run loop runs");
    let mut decisions = 0u64;
    while let Some(d) = s.decision() {
        if decisions == DECISION_CAP {
            break;
        }
        let legal = s.legal();
        let c = choose(Agent::Uniform, d, &legal, &mut agent);
        s.step(c, &mut chance).expect("a legal choice");
        decisions += 1;
    }
    let ended = s.decision().is_none();
    black_box(&s);
    Tally {
        games: 1,
        ended: ended as u64,
        decisions,
        fewest: decisions,
        most: decisions,
        ended_nanos: if ended { start.elapsed().as_nanos() } else { 0 },
        ended_decisions: if ended { decisions } else { 0 },
    }
}

fn pool_of(n: &str) -> &'static [&'static str] {
    let n: usize = n.parse().expect("the pool is a number of cards");
    selfcheck::pool(n)
        .unwrap_or_else(|| panic!("a pool of 26 or 29 to {} cards, not {n}", selfcheck::KINGDOM_CARDS.len()))
}

fn play(pool: &[&str], games: u64, threads: u64, seed: u64) {
    let start = Instant::now();
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let mut tally = Tally::default();
                    let mut g = t;
                    while g < games {
                        tally.add(&game(pool, seed, g));
                        g += threads;
                    }
                    tally
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().expect("a worker")).collect()
    });
    let secs = start.elapsed().as_secs_f64();
    let mut all = Tally::default();
    for t in &tallies {
        all.add(t);
    }
    println!(
        "play pool={} games={} ended={} threads={threads} decisions={} decisions_per_game={:.1} fewest={} most={} \
         seconds={secs:.3} games_per_second={:.1} decisions_per_second={:.0} \
         ended_games_per_thread_second={:.1} ended_decisions_per_game={:.1}",
        pool.len(),
        all.games,
        all.ended,
        all.decisions,
        all.decisions as f64 / all.games as f64,
        all.fewest,
        all.most,
        all.games as f64 / secs,
        all.decisions as f64 / secs,
        all.ended as f64 / (all.ended_nanos as f64 / 1e9),
        all.ended_decisions as f64 / all.ended as f64,
    );
}

fn soak(pool: &[&str], seconds: u64, threads: u64, seed: u64) {
    let end = Instant::now() + Duration::from_secs(seconds);
    let games: Vec<u64> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let mut g = t;
                    let mut n = 0;
                    while Instant::now() < end {
                        black_box(game(pool, seed, g));
                        g += threads;
                        n += 1;
                    }
                    n
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().expect("a worker")).collect()
    });
    println!("soak pool={} threads={threads} seconds={seconds} games={}", pool.len(), games.iter().sum::<u64>());
}

/// Nanoseconds per call of `f`, the mean of `reps` calls.
fn per_call(reps: u32, mut f: impl FnMut()) -> f64 {
    let t = Instant::now();
    for _ in 0..reps {
        f();
    }
    t.elapsed().as_nanos() as f64 / reps as f64
}

/// One figure per position, in the order they were taken.
#[derive(Default)]
struct Series(Vec<f64>);

impl Series {
    fn print(&mut self, name: &str) {
        let v = &mut self.0;
        if v.is_empty() {
            return println!("{name} n=0");
        }
        v.sort_by(|a, b| a.partial_cmp(b).expect("a number"));
        let q = |p: f64| v[(((v.len() - 1) as f64) * p).round() as usize];
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        println!(
            "{name} n={} median_ns={:.1} p99_ns={:.1} min_ns={:.1} max_ns={:.1} mean_ns={mean:.1}",
            v.len(),
            q(0.5),
            q(0.99),
            v[0],
            v[v.len() - 1]
        );
    }
}

fn state_times(pool: &[&str], positions: u64, stride: u64, seed: u64) {
    println!(
        "sizes State={} Observation={} Kinds={} row_bytes={} mask_bytes={}",
        std::mem::size_of::<State>(),
        std::mem::size_of::<Observation>(),
        std::mem::size_of::<Kinds>(),
        encode::LEN * std::mem::size_of::<i16>(),
        Choice::SPACE,
    );
    let (mut copy, mut copy_into, mut legal, mut step, mut observe, mut enc, mut row, mut kinds_of) = (
        Series::default(),
        Series::default(),
        Series::default(),
        Series::default(),
        Series::default(),
        Series::default(),
        Series::default(),
        Series::default(),
    );
    let mut obs_row = vec![0i16; encode::LEN];
    let mut mask = vec![false; Choice::SPACE];
    let mut encodable_games = 0u64;
    let (mut games, mut taken, mut decisions, mut steps_run) = (0u64, 0u64, 0u64, 0u64);
    let mut g = 0;
    while taken < positions {
        let (chance_seed, agent_seed) = seeds(seed, g);
        g += 1;
        let mut chance = Rng::new(chance_seed);
        let mut agent = Rng::new(agent_seed);
        let kingdom = random_kingdom_of(&mut agent, pool);
        let mut s = kingdom.start(Rules::default(), &mut chance).expect("setup");
        let kinds = Kinds::of(&s.observe(Player::P0));
        // A row cannot say every card (`encode::check_setup`): `encode` and `actor_row` are
        // timed only in the games whose setup it accepts.
        let encodable = encode::check_setup(&s.observe(Player::P0)).is_ok();
        encodable_games += encodable as u64;
        kinds_of.0.push({
            let o = s.observe(Player::P0);
            per_call(200, || {
                black_box(Kinds::of(black_box(&o)));
            })
        });
        games += 1;
        let mut n = 0u64;
        while let Some(d) = s.decision() {
            if n == DECISION_CAP || taken == positions {
                break;
            }
            let lg = s.legal();
            let c = choose(Agent::Uniform, d, &lg, &mut agent);
            // The bound keeps one game that does not end from giving every position.
            if n % stride == stride / 2 && n < POSITIONS_FROM_A_GAME {
                taken += 1;
                let pos = s;
                let ch = chance;
                let base = per_call(2000, || {
                    let t: State = *black_box(&pos);
                    black_box(&t);
                });
                copy.0.push(base);
                let mut there = pos;
                copy_into.0.push(per_call(2000, || {
                    black_box(&mut there).clone_from(black_box(&pos));
                }));
                legal.0.push(per_call(500, || {
                    black_box(black_box(&pos).legal());
                }));
                let both = per_call(200, || {
                    let mut t: State = *black_box(&pos);
                    let mut chance = ch;
                    t.step(black_box(c), &mut chance).expect("a legal choice");
                    black_box(&t);
                });
                step.0.push((both - base).max(0.0));
                steps_run += 200;
                let viewer = d.actor;
                observe.0.push(per_call(200, || {
                    black_box(black_box(&pos).observe(viewer));
                }));
                if !encodable {
                    s.step(c, &mut chance).expect("a legal choice");
                    n += 1;
                    continue;
                }
                let o = pos.observe(viewer);
                enc.0.push(per_call(200, || {
                    encode::encode(black_box(&o), &kinds, &mut obs_row).expect("encodes");
                }));
                row.0.push(per_call(200, || {
                    let w = actor_row(black_box(&pos), &kinds, &mut obs_row, &mut mask).expect("encodes");
                    black_box(w);
                }));
            }
            s.step(c, &mut chance).expect("a legal choice");
            n += 1;
        }
        decisions += n;
    }
    println!("positions pool={} games_played={games} encodable_games={encodable_games} positions={taken} stride={stride} decisions_played={decisions} step_reps={steps_run}", pool.len());
    copy.print("copy");
    copy_into.print("copy_into");
    legal.print("legal");
    step.print("step_less_copy");
    observe.print("observe");
    enc.print("encode");
    row.print("actor_row");
    kinds_of.print("kinds_of_per_game");
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize| -> u64 { args.get(i).and_then(|a| a.parse().ok()).expect("a number") };
    match args.first().map(String::as_str) {
        Some("play") if args.len() == 5 => play(pool_of(&args[1]), num(2), num(3).max(1), num(4)),
        Some("state") if args.len() == 5 => state_times(pool_of(&args[1]), num(2), num(3).max(1), num(4)),
        Some("soak") if args.len() == 5 => soak(pool_of(&args[1]), num(2), num(3).max(1), num(4)),
        _ => {
            eprintln!("usage: speed play|soak <pool> <games|seconds> <threads> <seed>\n       speed state <pool> <positions> <stride> <seed>");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
