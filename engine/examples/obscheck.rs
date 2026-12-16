//! Runs the observation check: complete games with each agent, every observation of every step
//! round-tripped through determinization, determinized playouts, every log replayed; then the
//! two-world checks, from the setup and from samples of one observation. Exits with status 1
//! on any failure.
//!
//! `cargo run --release --example obscheck -- [games per agent] [playouts per game] [pairs] [seed] [turn cap]`

use std::process::ExitCode;
use std::time::Instant;

use dominion_engine::obscheck::{run, sampled_worlds, two_worlds, Config};
use dominion_engine::selfcheck::Agent;

fn main() -> ExitCode {
    let args: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("numbers only")).collect();
    let arg = |i: usize, default: u64| args.get(i).copied().unwrap_or(default);
    let (games, playouts, pairs, seed) = (arg(0, 1000), arg(1, 5), arg(2, 1000), arg(3, 1));
    let turn_cap = u16::try_from(arg(4, 1000)).expect("a turn cap below 65536");
    let mut failed = false;
    for agent in [Agent::Uniform, Agent::Greedy] {
        let t = Instant::now();
        let r = run(&Config { games, seed, agent, turn_cap, playouts });
        println!("{r}");
        println!("seconds {:.2}", t.elapsed().as_secs_f64());
        failed |= r.failures + r.panics > 0
            || r.replays_equal != r.replays
            || r.partial_equal != r.partial_replays
            || r.replays + r.capped != r.games;
    }
    for check in [two_worlds, sampled_worlds] {
        let t = Instant::now();
        let r = check(pairs, seed);
        println!("{r}");
        println!("seconds {:.2}", t.elapsed().as_secs_f64());
        failed |= !r.clean();
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
