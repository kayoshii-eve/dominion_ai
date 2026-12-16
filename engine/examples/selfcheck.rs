//! Runs the self-check: complete games with each agent, every step checked, and the replay
//! check. Exits with status 1 on any failure.
//!
//! `cargo run --release --example selfcheck -- [games per agent] [replay games] [seed] [turn cap] [pool]`
//!
//! The pool is the number of kingdom cards the kingdoms are drawn from: 26 for the base set
//! alone, which plays the games of the units before the probe cards seed for seed, or the
//! default, every kingdom card the engine runs.

use std::process::ExitCode;
use std::time::Instant;

use dominion_engine::selfcheck::{replay_check, run, Agent, Config, BASE_SET, KINGDOM_CARDS};

fn main() -> ExitCode {
    let args: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("numbers only")).collect();
    let arg = |i: usize, default: u64| args.get(i).copied().unwrap_or(default);
    let (games, replays, seed) = (arg(0, 1000), arg(1, 100), arg(2, 1));
    let turn_cap = u16::try_from(arg(3, 1000)).expect("a turn cap below 65536");
    let pool: &'static [&'static str] = match arg(4, KINGDOM_CARDS.len() as u64) {
        26 => &BASE_SET,
        n if n == KINGDOM_CARDS.len() as u64 => &KINGDOM_CARDS,
        n => panic!("a pool of 26 or {} cards, not {n}", KINGDOM_CARDS.len()),
    };
    let mut failed = false;
    for agent in [Agent::Uniform, Agent::Greedy] {
        let t = Instant::now();
        let r = run(&Config { games, seed, agent, turn_cap, pool });
        println!("{r}");
        println!("seconds {:.2}", t.elapsed().as_secs_f64());
        failed |= r.failures() > 0 || r.maxima.stack > r.maxima.stack_bound;
    }
    let t = Instant::now();
    let r = replay_check(&Config { games: replays, seed, agent: Agent::Uniform, turn_cap, pool });
    println!("{r}");
    println!("seconds {:.2}", t.elapsed().as_secs_f64());
    failed |= r.replays_equal != r.games || r.copies_independent != r.games;
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
