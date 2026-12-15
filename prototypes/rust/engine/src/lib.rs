pub mod cards;
pub mod game;
pub mod rng;

pub use game::{Action, Game, Outcome};
pub use rng::Rng;

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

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

pub fn greedy_action(g: &Game, agent: &mut Rng) -> Action {
    let legal = g.legal();
    if agent.below(10) == 0 {
        return legal[agent.below(legal.len())];
    }
    let score = |a: &Action, noise: usize| -> usize {
        match *a {
            Action::Play(_) | Action::Reveal => 100,
            Action::Pick(_) => 50 + noise,
            Action::Buy(k) => {
                let def = &cards::CARDS[k as usize];
                10 + def.cost as usize + 8 * def.potion_cost as usize + noise
            }
            Action::End | Action::Decline => 0,
        }
    };
    let scored: Vec<usize> = legal.iter().map(|a| score(a, agent.below(4))).collect();
    let best = *scored.iter().max().unwrap();
    let top: Vec<usize> = (0..legal.len()).filter(|&i| scored[i] == best).collect();
    legal[top[agent.below(top.len())]]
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
