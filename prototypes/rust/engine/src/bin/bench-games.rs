use engine::*;
use std::time::Instant;

fn main() {
    let games = required("games");
    let seed = required("seed");
    let mut decisions = 0u64;
    let mut normal_turns = 0u64;
    let mut capped = 0u64;
    let mut wins = [0u64; 2];
    let mut ties = 0u64;
    let mut checksum = 0u64;
    let start = Instant::now();
    for i in 0..games {
        let mut g = Game::new(game_seed(seed, i), false);
        let mut agent = Rng::new(agent_seed(seed, i));
        while g.decision().is_some() {
            let a = random_action(&g, &mut agent);
            g.step(a);
            decisions += 1;
        }
        normal_turns += g.total_normal_turns as u64;
        if g.outcome == Outcome::Capped {
            capped += 1;
        } else {
            match g.winner() {
                Some(p) => wins[p] += 1,
                None => ties += 1,
            }
        }
        let score = ((g.vp(0) as u64) << 32) ^ (g.vp(1) as u32 as u64);
        checksum = rng::splitmix(checksum ^ score);
    }
    let seconds = start.elapsed().as_secs_f64();
    let n = games as f64;
    println!(
        "{{\"games\": {games}, \"seconds\": {seconds:.4}, \"games_per_sec\": {:.1}, \"decisions\": {decisions}, \"decisions_per_sec\": {:.0}, \"mean_normal_turns_per_game\": {:.2}, \"mean_decisions_per_game\": {:.2}, \"capped_games\": {capped}, \"wins_p0\": {}, \"wins_p1\": {}, \"ties\": {ties}, \"final_state_checksum\": \"{checksum:016x}\"}}",
        n / seconds,
        decisions as f64 / seconds,
        normal_turns as f64 / n,
        decisions as f64 / n,
        wins[0],
        wins[1],
    );
}
