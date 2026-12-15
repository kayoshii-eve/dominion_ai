pub mod cards;
pub mod game;
pub mod rng;

pub use game::{Action, Game, Outcome};
pub use rng::Rng;

pub fn game_seed(seed: u64, i: u64) -> u64 {
    rng::splitmix(seed ^ rng::splitmix(i))
}

pub fn agent_seed(seed: u64, i: u64) -> u64 {
    rng::splitmix(game_seed(seed, i) ^ 0x5eed_a6e7)
}

pub fn random_action(g: &Game, agent: &mut Rng) -> Action {
    let legal = g.legal();
    legal[agent.below(legal.len())]
}

pub fn arg(name: &str) -> Option<u64> {
    let flag = format!("--{name}");
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| *a == flag)?;
    let v = args.get(i + 1).unwrap_or_else(|| panic!("{flag} needs a value"));
    Some(v.parse().unwrap_or_else(|_| panic!("{flag} expects an integer, got {v}")))
}

pub fn required(name: &str) -> u64 {
    arg(name).unwrap_or_else(|| panic!("missing --{name}"))
}
