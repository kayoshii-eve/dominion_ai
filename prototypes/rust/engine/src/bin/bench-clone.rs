use engine::*;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let games = required("games");
    let seed = required("seed");
    let every = required("every");
    let reps = required("reps");
    let mut samples: Vec<f64> = Vec::new();
    let mut checksum = 0u64;
    for i in 0..games {
        let mut g = Game::new(game_seed(seed, i), false);
        let mut agent = Rng::new(agent_seed(seed, i));
        let mut n = 0u64;
        while g.decision().is_some() {
            if n.is_multiple_of(every) {
                let t0 = Instant::now();
                for _ in 0..reps {
                    let c = black_box(g.clone());
                    checksum = checksum.wrapping_add(c.fingerprint());
                }
                samples.push(t0.elapsed().as_nanos() as f64 / reps as f64);
            }
            let a = random_action(&g, &mut agent);
            g.step(a);
            n += 1;
        }
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let len = samples.len();
    let mean = samples.iter().sum::<f64>() / len as f64;
    println!(
        "{{\"samples\": {len}, \"clone_ns_median\": {:.1}, \"clone_ns_mean\": {mean:.1}, \"clone_ns_p95\": {:.1}, \"reps\": {reps}, \"clone_checksum\": \"{checksum:016x}\"}}",
        samples[len / 2],
        samples[(len * 95 / 100).min(len - 1)],
    );
}
