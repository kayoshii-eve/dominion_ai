//! The Rust-only driver of `VecEnv`: the batch checks at full size, the speed numbers, and the
//! encoding's field table. Exits 1 when a check fails.
//!
//! `cargo run --release --example batch -- check <lossless games> <sampled pairs> <opening pairs> <equivalence games>
//!     <reproducible games> <seed> [pool]`
//! `cargo run --release --example batch -- turns <games> <rows> <seed> [pool]`
//! `cargo run --release --example batch -- speed <rows> <calls> <seed> [pool]`
//! `cargo run --release --example batch -- parts <states> <seed>`
//! `cargo run --release --example batch -- layout`
//!
//! The pool is the number of kingdom cards random kingdoms are drawn from (`selfcheck::pool`): 26
//! for the base set alone, which plays the games of the units before the probe cards seed for
//! seed, 29 for the cards before Ratcatcher, 30 for those before Band of Misfits, or the default,
//! `KINGDOM_CARDS` (the 33 kingdom cards that ran before Pooka), 34 with Way of the Mouse, 35
//! with the Event Inheritance as well, 36 with the Traits, 37 with Tomb and Pooka, or 38 with
//! Druid; `full` is no numbered pool: every card setup accepts less those the encoding refuses
//! (`encode::check_setup`), computed, with the ones left out printed.
//!
//! A `lossless` game that passes `DEFAULT_TURN_LIMIT` turns is counted as `limited`, and more than
//! `MAX_LIMITED_PERCENT` of the games limited fails the check; one that reaches the decision cap
//! is `capped`, one that begins a turn after its end is `past_end`, and any of these fails it.

use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use dominion_engine::batchcheck::{self, Arrays, Limits, WithCards};
use dominion_engine::encode::{self, Kinds};
use dominion_engine::selfcheck::{self, Agent, KINGDOM_CARDS};
use dominion_engine::{Choice, Observation, Player, Rng, Rules, State, VecEnv, DEFAULT_TURN_LIMIT};

/// The pool argument `full`: every card setup accepts that the encoding takes.
const FULL: u64 = u64::MAX;

/// The arguments as numbers, `full` as `FULL`.
fn numbers(args: &[String]) -> Vec<u64> {
    args.iter().map(|a| if a == "full" { FULL } else { a.parse().expect("numbers or full") }).collect()
}

/// `batchcheck::full_pool`, with what it leaves out printed.
fn full() -> &'static [&'static str] {
    let (pool, refused) = batchcheck::full_pool(&encode::check_setup);
    for e in refused {
        println!("full leaves out: {e:?}");
    }
    println!("pool full cards={}", pool.len());
    pool.leak()
}

/// The pool numbered by the argument, `KINGDOM_CARDS` when none is given, which it prints.
fn pool(arg: Option<&u64>) -> &'static [&'static str] {
    let n = arg.copied().unwrap_or(KINGDOM_CARDS.len() as u64);
    if n == FULL {
        return full();
    }
    let pool = selfcheck::pool(n as usize).unwrap_or_else(|| panic!("no pool is numbered {n}"));
    println!("pool {n}");
    pool
}

fn check(args: &[u64]) -> ExitCode {
    let [games, sampled, opening, equal, repeat, seed] = args[..args.len().min(6)] else {
        panic!(
            "check <lossless games> <sampled pairs> <opening pairs> <equivalence games> <reproducible games> <seed> [pool]"
        )
    };
    let pool = pool(args.get(6));
    let mut failed = false;
    let mut timed = |name: &str, run: &mut dyn FnMut() -> (String, bool)| {
        let t = Instant::now();
        let (line, ok) = run();
        println!("{line}\n{name} seconds={:.2}", t.elapsed().as_secs_f64());
        failed |= !ok;
    };
    let probe = pool.contains(&"Possession");
    let mut capped = false;
    timed("lossless", &mut || {
        let l = batchcheck::lossless(games, seed, pool, Limits::default());
        // At a size where every landscape field must have been exercised, a pool that names Overlord,
        // the Way or the Event must have reached Debt, the set-aside card and a purchase.
        let seen = |card: &str, count: u64| games < 200 || !pool.contains(&card) || count > 0;
        let live = seen("Overlord", l.debt) && seen("Way of the Mouse", l.mouse) && seen("Inheritance", l.inherited);
        capped = l.capped > 0;
        (l.to_string(), !l.failed() && live)
    });
    // A game with no end inside the turn limit may keep a later part from ever returning.
    if capped {
        return ExitCode::FAILURE;
    }
    timed("two_worlds", &mut || {
        let t = batchcheck::two_worlds(sampled, opening, seed, pool);
        (t.to_string(), !t.failed())
    });
    if probe {
        timed("possessed_worlds", &mut || {
            let p = batchcheck::possessed_worlds(sampled / 2, seed, pool);
            (p.to_string(), !p.failed() && p.possessor > 0 && p.possessed_later > 0)
        });
    }
    timed("actor_rows", &mut || {
        let rule = Box::new(batchcheck::pool_kingdoms(pool));
        let a = batchcheck::actor_rows(64, 1000, seed, rule, Agent::Uniform, DEFAULT_TURN_LIMIT);
        (a.to_string(), a.mismatches == 0 && a.done > 0)
    });
    if probe {
        timed("actor_rows", &mut || {
            let rule = WithCards { pool, cards: &["Possession", "Outpost"] };
            let a = batchcheck::actor_rows(64, 1000, seed, Box::new(rule), Agent::Greedy, DEFAULT_TURN_LIMIT);
            let looked = a.possessed > 0 && a.outpost > 0 && a.actor_not_turn_player > a.possessed;
            (format!("with Possession and Outpost, greedy: {a}"), a.mismatches == 0 && a.done > 0 && looked)
        });
    }
    for auto_single in [true, false] {
        timed("equivalence", &mut || {
            let e = batchcheck::equivalence(256, equal, seed, Rules { auto_single }, pool);
            (format!("auto_single={auto_single} {e}"), e.games == equal && e.equal == equal)
        });
    }
    timed("reproducible", &mut || {
        let r = batchcheck::reproducible(64, 600, &[1, 7, 64, 256], repeat, seed, pool);
        (r.to_string(), r.calls_equal == r.calls && r.games_equal == r.games)
    });
    timed("seats", &mut || {
        let ok = batchcheck::seats_alternate(seed, 1_000_000);
        (format!("seats_alternate games=1000000 {ok}"), ok)
    });
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The turns each step starts, with `auto_single` on and off: fails when a step starts more than
/// two, the bound `MAX_TURN_LIMIT` rests on.
fn turns(args: &[u64]) -> ExitCode {
    let [games, rows, seed] = args[..args.len().min(3)] else { panic!("turns <games> <rows> <seed> [pool]") };
    let pool = pool(args.get(3));
    let mut failed = false;
    for auto_single in [true, false] {
        let t = Instant::now();
        let r = batchcheck::turns_per_step(rows as usize, games, seed, Rules { auto_single }, pool);
        println!("auto_single={auto_single} {r}\nseconds={:.2}", t.elapsed().as_secs_f64());
        failed |= r.widest > 2 || r.games < games;
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// `VecEnv` with a uniform policy that reads only the masks, timed by part.
fn speed(args: &[u64]) {
    let [rows, calls, seed] = args[..args.len().min(3)] else { panic!("speed <rows> <calls> <seed> [pool]") };
    let pool = pool(args.get(3));
    let n = rows as usize;
    let rule = Box::new(batchcheck::pool_kingdoms(pool));
    let mut env = VecEnv::new(n, seed, Rules::default(), rule, DEFAULT_TURN_LIMIT).expect("rows > 0");
    let mut a = Arrays::new(n);
    env.reset(&mut a.buffers()).expect("set up");
    let mut pick = Rng::new(seed);
    let mut actions = vec![0u16; n];
    let (mut policy, mut stepping, mut games) = (0u128, 0u128, 0u64);
    let before = env.timing();
    let wall = Instant::now();
    for _ in 0..calls {
        let t = Instant::now();
        for (i, x) in actions.iter_mut().enumerate() {
            *x = batchcheck::uniform(a.mask(i), &mut pick);
        }
        policy += t.elapsed().as_nanos();
        let t = Instant::now();
        env.step(&actions, &mut a.buffers()).expect("answers from the masks");
        stepping += t.elapsed().as_nanos();
        games += a.done.iter().filter(|&&d| d).count() as u64;
    }
    let secs = wall.elapsed().as_secs_f64();
    let t = env.timing();
    let decisions = rows * calls;
    let per = |ns: u128| ns as f64 / decisions as f64;
    let (engine, start, write) =
        (t.engine_ns - before.engine_ns, t.start_ns - before.start_ns, t.write_ns - before.write_ns);
    println!(
        "preliminary rows={rows} calls={calls} decisions={decisions} games={games} seconds={secs:.3} \
         decisions_per_second={:.0} games_per_second={:.1}",
        decisions as f64 / secs,
        games as f64 / secs
    );
    println!(
        "ns_per_decision total={:.1} step_call={:.1} engine={:.1} new_games={:.1} write_rows={:.1} \
         step_other={:.1} policy={:.1}",
        per(wall_ns(secs)),
        per(stepping),
        per(engine as u128),
        per(start as u128),
        per(write as u128),
        per(stepping - (engine + start + write) as u128),
        per(policy)
    );
}

fn wall_ns(secs: f64) -> u128 {
    (secs * 1e9) as u128
}

/// The parts of writing one row, each timed alone over the same states: the observation, the
/// encoding, the mask; and finding a game's kinds, once per game.
fn parts(args: &[u64]) {
    let [count, seed] = args[..] else { panic!("parts <states> <seed>") };
    let mut pick = Rng::new(seed);
    let mut states: Vec<(State, Kinds)> = Vec::new();
    let mut kinds_ns = 0u128;
    let mut games = 0u64;
    while (states.len() as u64) < count {
        let mut chance = Rng::new(pick.next_u64());
        let kingdom = dominion_engine::selfcheck::random_kingdom(&mut pick);
        let mut s = kingdom.start(Rules::default(), &mut chance).expect("set up");
        let first = s.observe(Player::P0);
        let t = Instant::now();
        let kinds = black_box(Kinds::of(black_box(&first)));
        kinds_ns += t.elapsed().as_nanos();
        games += 1;
        while s.decision().is_some() {
            if pick.below(16) == 0 {
                states.push((s, kinds));
            }
            let legal = s.legal();
            s.step(legal.as_slice()[pick.below(legal.len() as u32) as usize], &mut chance).expect("legal");
        }
    }
    let n = states.len() as f64;
    let t = Instant::now();
    for (s, _) in &states {
        black_box(black_box(s).observe(s.decision().expect("at a decision").actor));
    }
    let observe = t.elapsed().as_nanos() as f64 / n;
    let views: Vec<(Observation, Kinds)> =
        states.iter().map(|(s, k)| (s.observe(s.decision().expect("at a decision").actor), *k)).collect();
    let mut row = vec![0i16; encode::LEN];
    let t = Instant::now();
    for (v, k) in &views {
        encode::encode(black_box(v), k, &mut row).expect("fits");
        black_box(&row);
    }
    let encoding = t.elapsed().as_nanos() as f64 / n;
    let rows: Vec<Vec<i16>> = views
        .iter()
        .map(|(v, k)| {
            let mut row = vec![0i16; encode::LEN];
            encode::encode(v, k, &mut row).expect("fits");
            row
        })
        .collect();
    let mut mask = vec![false; Choice::SPACE];
    let t = Instant::now();
    for row in &rows {
        mask.fill(false);
        for &i in encode::legal_indices(black_box(row)) {
            mask[i as usize] = true;
        }
        black_box(&mask);
    }
    let masking = t.elapsed().as_nanos() as f64 / n;
    println!(
        "preliminary states={} games={games} ns_per_row observe={observe:.1} encode={encoding:.1} mask={masking:.1} \
         ns_per_game kinds={:.1}",
        states.len(),
        kinds_ns as f64 / games as f64
    );
}

/// The field table of the design document, one line per field.
fn layout() {
    println!("encode::VERSION {} encode::LEN {} bytes {}", encode::VERSION, encode::LEN, 2 * encode::LEN);
    for f in encode::FIELDS {
        println!("| `{}` | {} | {} | `{}` |", f.name, f.offset, f.shape, f.reader);
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check") => check(&numbers(&args[1..])),
        Some("turns") => turns(&numbers(&args[1..])),
        Some("speed") => {
            speed(&numbers(&args[1..]));
            ExitCode::SUCCESS
        }
        Some("parts") => {
            parts(&numbers(&args[1..]));
            ExitCode::SUCCESS
        }
        Some("layout") => {
            layout();
            ExitCode::SUCCESS
        }
        _ => panic!("check | turns | speed | parts | layout"),
    }
}
