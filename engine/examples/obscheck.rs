//! Runs the observation check: complete games with each agent, every observation of every step
//! round-tripped through determinization, determinized playouts, every log replayed; then the
//! two-world checks, from the setup, from samples of one observation, from worlds that share
//! the other player's hand, around a possessed turn, at Throne Room's play of each card, and at a
//! Militia that makes the other player discard cards which act when discarded.
//! Exits with status 1 on any failure.
//!
//! `cargo run --release --example obscheck -- [games per agent] [playouts per game] [pairs] [seed] [turn cap] [pool]`
//!
//! The pool is the number of kingdom cards the kingdoms are drawn from (`selfcheck::pool`): 26 for
//! the base set alone, 29 for the cards before Ratcatcher, 30 for those before Band of Misfits, or
//! the default, `KINGDOM_CARDS` (the 33 kingdom cards that ran before Pooka).
//!
//! The games and pairs run on `CHECK_THREADS` threads (default: the machine's available
//! parallelism, at most 12). The printed lines, apart from `seconds`, and the exit status do not
//! depend on the thread count.

use std::process::ExitCode;
use std::time::Instant;

use dominion_engine::obscheck::{
    discard_worlds, hand_worlds, possessed_worlds, run, sampled_worlds, throne_worlds, two_worlds, Config,
};
use dominion_engine::selfcheck::{self, Agent, KINGDOM_CARDS};

fn main() -> ExitCode {
    let args: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("numbers only")).collect();
    let arg = |i: usize, default: u64| args.get(i).copied().unwrap_or(default);
    let (games, playouts, pairs, seed) = (arg(0, 1000), arg(1, 5), arg(2, 1000), arg(3, 1));
    let turn_cap = u16::try_from(arg(4, 1000)).expect("a turn cap below 65536");
    let n = arg(5, KINGDOM_CARDS.len() as u64);
    let pool = selfcheck::pool(n as usize).unwrap_or_else(|| {
        panic!(
            "a pool of 26, of 29 to {} cards, 34 to 49, 51 to 67, 69, 70, or 0 (every card setup accepts), not {n}",
            KINGDOM_CARDS.len()
        )
    });
    let mut failed = false;
    for agent in [Agent::Uniform, Agent::Greedy] {
        let t = Instant::now();
        let r = run(&Config { games, seed, agent, turn_cap, playouts, pool });
        println!("{r}");
        println!("seconds {:.2}", t.elapsed().as_secs_f64());
        failed |= r.failed();
    }
    for check in [two_worlds, sampled_worlds, hand_worlds, possessed_worlds, throne_worlds, discard_worlds] {
        let t = Instant::now();
        let r = check(pairs, seed, pool);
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
