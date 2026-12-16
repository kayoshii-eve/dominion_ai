//! The Rust-only driver of `VecEnv`: the batch checks at full size, the speed numbers, and the
//! encoding's field table. Exits 1 when a check fails.
//!
//! `cargo run --release --example batch -- check <lossless games> <sampled pairs> <opening pairs> <equivalence games>
//!     <reproducible games> <seed>`
//! `cargo run --release --example batch -- speed <rows> <calls> <seed>`
//! `cargo run --release --example batch -- parts <states> <seed>`
//! `cargo run --release --example batch -- layout`

use std::hint::black_box;
use std::process::ExitCode;
use std::time::Instant;

use dominion_engine::batchcheck::{self, Arrays};
use dominion_engine::encode::{self, Kinds};
use dominion_engine::{random_kingdoms, Choice, Observation, Player, Rng, Rules, State, VecEnv, DEFAULT_TURN_LIMIT};

fn numbers(args: &[String]) -> Vec<u64> {
    args.iter().map(|a| a.parse().expect("numbers only")).collect()
}

fn check(args: &[u64]) -> ExitCode {
    let [games, sampled, opening, equal, repeat, seed] = args[..] else {
        panic!("check <lossless games> <sampled pairs> <opening pairs> <equivalence games> <reproducible games> <seed>")
    };
    let mut failed = false;
    let mut timed = |name: &str, run: &mut dyn FnMut() -> (String, bool)| {
        let t = Instant::now();
        let (line, ok) = run();
        println!("{line}\n{name} seconds={:.2}", t.elapsed().as_secs_f64());
        failed |= !ok;
    };
    timed("lossless", &mut || {
        let l = batchcheck::lossless(games, seed);
        (l.to_string(), !l.failed())
    });
    timed("two_worlds", &mut || {
        let t = batchcheck::two_worlds(sampled, opening, seed);
        (t.to_string(), !t.failed())
    });
    timed("actor_rows", &mut || {
        let a = batchcheck::actor_rows(64, 1000, seed);
        (a.to_string(), a.mismatches == 0 && a.done > 0)
    });
    for auto_single in [true, false] {
        timed("equivalence", &mut || {
            let e = batchcheck::equivalence(256, equal, seed, Rules { auto_single });
            (format!("auto_single={auto_single} {e}"), e.games == equal && e.equal == equal)
        });
    }
    timed("reproducible", &mut || {
        let r = batchcheck::reproducible(64, 600, &[1, 7, 64, 256], repeat, seed);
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

/// `VecEnv` with a uniform policy that reads only the masks, timed by part.
fn speed(args: &[u64]) {
    let [rows, calls, seed] = args[..] else { panic!("speed <rows> <calls> <seed>") };
    let n = rows as usize;
    let mut env =
        VecEnv::new(n, seed, Rules::default(), Box::new(random_kingdoms()), DEFAULT_TURN_LIMIT).expect("rows > 0");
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
        _ => panic!("check | speed | parts | layout"),
    }
}
