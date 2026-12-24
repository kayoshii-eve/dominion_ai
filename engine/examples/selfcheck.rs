//! Runs the self-check: complete games with each agent, every step checked, and the replay
//! check. Exits with status 1 on any failure.
//!
//! `cargo run --release --example selfcheck -- [games per agent] [replay games] [seed] [turn cap] [pool] [game]`
//!
//! A report names the first game of each distinct failure (`failure game N: ...`). With the
//! sixth argument, that game alone is played with each agent, and where it fails each step is
//! printed up to the failure: the other arguments stay as in the run.
//!
//! The pool is the number of kingdom cards the kingdoms are drawn from (`selfcheck::pool`): 26 for
//! the base set alone, which draws the kingdoms of the units before the probe cards seed for seed,
//! 29 for the cards before Ratcatcher, 30 for those before Band of Misfits, or the default,
//! `KINGDOM_CARDS` (the 33 kingdom cards that ran before Pooka). 0 is every card setup accepts: that
//! pool grows with the engine, so its games compare with no other version's.
//!
//! The games run on `CHECK_THREADS` threads (default: the machine's available parallelism, at
//! most 12). The printed lines, apart from `seconds`, and the exit status do not depend on the
//! thread count.

use std::process::ExitCode;
use std::time::Instant;

use dominion_engine::selfcheck::{self, game_alone, replay_check, run, Agent, Config, KINGDOM_CARDS};

fn main() -> ExitCode {
    let args: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("numbers only")).collect();
    let arg = |i: usize, default: u64| args.get(i).copied().unwrap_or(default);
    let (games, replays, seed) = (arg(0, 1000), arg(1, 100), arg(2, 1));
    let turn_cap = u16::try_from(arg(3, 1000)).expect("a turn cap below 65536");
    let n = arg(4, KINGDOM_CARDS.len() as u64);
    let pool = selfcheck::pool(n as usize).unwrap_or_else(|| {
        panic!(
<<<<<<< HEAD
            "a pool of 26, of 29 to {} cards, 34 (with Way of the Mouse), 35 (and Inheritance), 36 (and the Traits), 37 (and Tomb and Pooka), 38 (37 and Druid), 39 (38 and Werewolf), 40 (37 and Seaside cards), 41 (38 and Alchemy cards), 42 (40 and the cards with a mat or set aside), 43 (38 and Dark Ages cards), 44 (42 and the cards with a trigger of their own), 45 (40 and Empires cards), 46 (40 and Adventures cards), 47 (40 and Menagerie cards), 48 (41, the Seaside cards of 40 and the plain Ways), 49 (40 and Plunder cards), 50 (52 and Nocturne cards), 51 (those of 40, 41 and Hinterlands cards), 52 (40, 41 and Intrigue cards), 53 (41, 42 and Prosperity cards), 54 (42 and Cornucopia and Guilds cards), 55 (52 and Allies cards), 56 (52 and Renaissance and Rising Sun cards), 57 (52 and the scoring Landmarks), 58 (52, the cards of 44 with a trigger and those that act on each gain), 59 (53 and Baker, Relic, Ducat, Acting Troupe and Ball), 60 (52, Archive, Gear and Crypt), 61 (52 and Menagerie Events), 62 (58 and seven plain Ways), 63 (58 and seven cards of Hinterlands and Intrigue), 64 (58, Groom, Watchtower, Den of Sin and Tunnel), 65 (58 and the piles of several kinds), 66 (52, the cards of 44 with a trigger, Ducat, the Projects and Flag Bearer), 67 (62 and the cards around Debt), 68 (67 and cards of Renaissance and Adventures) or 0 (every card setup accepts), not {n}",
=======
            "a pool of 26, of 29 to {} cards, 34 (with Way of the Mouse), 35 (and Inheritance), 36 (and the Traits), 37 (and Tomb and Pooka), 38 (37 and Druid), 39 (38 and Werewolf), 40 (37 and Seaside cards), 41 (38 and Alchemy cards), 42 (40 and the cards with a mat or set aside), 43 (38 and Dark Ages cards), 44 (42 and the cards with a trigger of their own), 45 (40 and Empires cards), 46 (40 and Adventures cards), 47 (40 and Menagerie cards), 48 (41, the Seaside cards of 40 and the plain Ways), 49 (40 and Plunder cards), 50 (52 and Nocturne cards), 51 (those of 40, 41 and Hinterlands cards), 52 (40, 41 and Intrigue cards), 53 (41, 42 and Prosperity cards), 54 (42 and Cornucopia and Guilds cards), 55 (52 and Allies cards), 56 (52 and Renaissance and Rising Sun cards), 57 (52 and the scoring Landmarks), 58 (52, the cards of 44 with a trigger and those that act on each gain), 59 (53 and Baker, Relic, Ducat, Acting Troupe and Ball), 60 (52, Archive, Gear and Crypt), 61 (52 and Menagerie Events), 62 (58 and seven plain Ways), 63 (58 and seven cards of Hinterlands and Intrigue), 64 (58, Groom, Watchtower, Den of Sin and Tunnel), 65 (58 and the piles of several kinds), 66 (52, the cards of 44 with a trigger, Ducat, the Projects and Flag Bearer), 67 (62 and the cards around Debt), 69 (Watchtower and Sewers beside the cards that act when gained or trashed) or 0 (every card setup accepts), not {n}",
>>>>>>> origin/main
            KINGDOM_CARDS.len()
        )
    });
    let mut failed = false;
    if let Some(&g) = args.get(5) {
        for agent in [Agent::Uniform, Agent::Greedy] {
            failed |= game_alone(&Config { games, seed, agent, turn_cap, pool }, g);
        }
        return if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS };
    }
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
