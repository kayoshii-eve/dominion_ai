use engine::*;
use std::panic::{self, AssertUnwindSafe};

struct Check {
    replay_mismatch: bool,
    clone_mismatch: bool,
    actions: Vec<Action>,
}

static GREEDY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

fn play_to_end(g: &mut Game, agent: &mut Rng, log: &mut Vec<Action>) {
    let greedy = *GREEDY.get().unwrap();
    while g.decision().is_some() {
        let a = if greedy { greedy_action(g, agent) } else { random_action(g, agent) };
        g.step(a);
        log.push(a);
    }
}

fn check_game(gs: u64, agent: u64) -> Check {
    let mut original = Game::new(gs, true);
    let mut actions = Vec::new();
    play_to_end(&mut original, &mut Rng::new(agent), &mut actions);

    let t = Rng::new(agent ^ 1).below(actions.len());
    let mut replay = Game::new(gs, true);
    let mut clone_mismatch = false;
    let mut untouched = None;
    let mut resumed = None;
    for (j, &a) in actions.iter().enumerate() {
        if j == t {
            let before = replay.clone();
            let mut branch = replay.clone();
            play_to_end(&mut branch, &mut Rng::new(agent ^ 2), &mut Vec::new());
            clone_mismatch |= replay != before;
            untouched = Some((replay.clone(), before));
            resumed = Some(replay.clone());
        }
        replay.step(a);
    }
    let (kept, reference) = untouched.unwrap();
    clone_mismatch |= kept != reference;
    let mut resumed = resumed.unwrap();
    for &a in &actions[t..] {
        resumed.step(a);
    }
    clone_mismatch |= resumed != original;

    Check { replay_mismatch: replay != original, clone_mismatch, actions }
}

fn main() {
    let games = required("games");
    let seed = required("seed");
    let args: Vec<String> = std::env::args().collect();
    GREEDY.set(args.windows(2).any(|w| w[0] == "--agent" && w[1] == "greedy")).unwrap();
    let mut invariant_failures = 0u64;
    let mut replay_mismatches = 0u64;
    let mut clone_mismatches = 0u64;
    let mut taken: std::collections::BTreeMap<String, u64> = Default::default();
    panic::set_hook(Box::new(|_| {}));
    for i in 0..games {
        let (gs, agent) = (game_seed(seed, i), agent_seed(seed, i));
        match panic::catch_unwind(AssertUnwindSafe(|| check_game(gs, agent))) {
            Ok(c) => {
                replay_mismatches += c.replay_mismatch as u64;
                clone_mismatches += c.clone_mismatch as u64;
                for a in &c.actions {
                    *taken.entry(engine::game::describe(*a)).or_default() += 1;
                }
                if c.replay_mismatch || c.clone_mismatch {
                    eprintln!("game {i}: replay_mismatch={} clone_mismatch={}", c.replay_mismatch, c.clone_mismatch);
                }
            }
            Err(e) => {
                invariant_failures += 1;
                if invariant_failures <= 5 {
                    let msg = e
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                        .unwrap_or_default();
                    eprintln!("game {i}: {msg}");
                }
            }
        }
    }
    eprintln!("actions taken: {taken:?}");
    println!(
        "{{\"games\": {games}, \"invariant_failures\": {invariant_failures}, \"replay_mismatches\": {replay_mismatches}, \"clone_mismatches\": {clone_mismatches}}}"
    );
    if invariant_failures + replay_mismatches + clone_mismatches > 0 {
        std::process::exit(1);
    }
}
