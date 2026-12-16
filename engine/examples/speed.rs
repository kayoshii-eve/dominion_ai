//! A preliminary speed line: complete games between uniform random agents on one fixed kingdom
//! (the five kingdom cards the loop runs), and the time of one whole-state copy, one observation
//! and one determinization, each of a state taken from the middle of a game. No invariant checks
//! run here. The machine is shared, so the numbers are preliminary.
//!
//! `cargo run --release --example speed -- [games] [copies] [observations]`

use std::hint::black_box;
use std::time::Instant;

use dominion_engine::{Kingdom, Observation, Player, Rng, Rules, State};

fn main() {
    let args: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("numbers only")).collect();
    let games = args.first().copied().unwrap_or(10_000);
    let copies = args.get(1).copied().unwrap_or(10_000_000);
    let views = args.get(2).copied().unwrap_or(1_000_000);
    let kingdom = Kingdom::from_names(&["Village", "Smithy", "Festival", "Laboratory", "Market"], &[]).expect("runs");

    let mut decisions = 0u64;
    let mut middle: Option<State> = None;
    let t = Instant::now();
    for g in 0..games {
        let mut chance = Rng::new(g);
        let mut agent = Rng::new(g ^ 0x5eed);
        let mut s = kingdom.start(Rules::default(), &mut chance).expect("setup");
        while s.decision().is_some() {
            let legal = s.legal();
            let c = legal.as_slice()[agent.below(legal.len() as u32) as usize];
            s.step(c, &mut chance).expect("legal");
            decisions += 1;
            if g == 0 && decisions == 200 {
                middle = Some(s);
            }
        }
        black_box(&s);
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "preliminary games={games} decisions={decisions} seconds={secs:.3} games_per_second={:.0} \
         decisions_per_second={:.0}",
        games as f64 / secs,
        decisions as f64 / secs
    );

    let state = middle.expect("game 0 reaches 200 decisions");
    let t = Instant::now();
    for _ in 0..copies {
        let copy: State = *black_box(&state);
        black_box(&copy);
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "preliminary copies={copies} bytes={} seconds={secs:.3} ns_per_copy={:.1}",
        std::mem::size_of::<State>(),
        secs * 1e9 / copies as f64
    );

    let t = Instant::now();
    for i in 0..views {
        let viewer = if i % 2 == 0 { Player::P0 } else { Player::P1 };
        black_box(black_box(&state).observe(viewer));
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "preliminary observations={views} bytes={} seconds={secs:.3} ns_per_observation={:.1}",
        std::mem::size_of::<Observation>(),
        secs * 1e9 / views as f64
    );

    let view = state.observe(Player::P0);
    let mut chance = Rng::new(9);
    let t = Instant::now();
    for _ in 0..views {
        black_box(black_box(&view).determinize(&mut chance));
    }
    let secs = t.elapsed().as_secs_f64();
    println!(
        "preliminary determinizations={views} seconds={secs:.3} ns_per_determinization={:.1}",
        secs * 1e9 / views as f64
    );
}
