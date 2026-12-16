//! A preliminary speed line: complete games between uniform random agents on one fixed kingdom
//! (the five kingdom cards the loop runs), and the time of one whole-state copy taken from the
//! middle of a game. No invariant checks run here. The machine is shared, so the numbers are
//! preliminary.
//!
//! `cargo run --release --example speed -- [games] [copies]`

use std::hint::black_box;
use std::time::Instant;

use dominion_engine::{Kingdom, Rng, Rules, State};

fn main() {
    let args: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("numbers only")).collect();
    let games = args.first().copied().unwrap_or(10_000);
    let copies = args.get(1).copied().unwrap_or(10_000_000);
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
}
