//! The caller's view of the engine, type-checked by `cargo check --all-targets` (G4). Setup,
//! the run loop and the turn run for the cards setup accepts, so `random_playout` runs; the
//! observation, log replay and batch bodies wait for later units, so `main` does not run to
//! its end yet.

use dominion_engine::{
    replay, Buffers, Choice, Event, GameLog, Kingdom, Observation, Player, Recorder, Rng, Rules, SetupError, State,
    UniformKingdom, VecEnv,
};

const KINGDOM: [&str; 5] = ["Village", "Smithy", "Festival", "Laboratory", "Market"];

/// A random playout. The same `Rng` picks the moves and decides which cards are drawn, so a
/// seed replays the game.
fn random_playout(kingdom: &Kingdom, seed: u64) -> Result<State, SetupError> {
    let mut rng = Rng::new(seed);
    let mut s = kingdom.start(Rules::default(), &mut rng)?;
    while s.decision().is_some() {
        let legal = s.legal();
        let c = legal.as_slice()[rng.below(legal.len() as u32) as usize];
        s.step(c, &mut rng).expect("chosen from legal()");
    }
    Ok(s)
}

/// One step of search: copy the state (a memcpy) and step the copy.
fn child(node: &State, c: Choice, rng: &mut Rng) -> State {
    let mut next = *node;
    next.step(c, rng).expect("chosen from node.legal()");
    next
}

/// One sampled playout for `viewer` from the real game: hidden cards are dealt from the
/// observation, and the sample holds no generator and no deck order, so it cannot read the
/// real game's future.
fn sampled_value(real: &State, viewer: Player, rng: &mut Rng) -> i32 {
    let view: Observation = real.observe(viewer);
    let mut s = view.determinize(rng);
    while s.decision().is_some() {
        let legal = s.legal();
        let c = legal.as_slice()[rng.below(legal.len() as u32) as usize];
        s = child(&s, c, rng);
    }
    let Some(result) = s.status().over() else { unreachable!("the loop ends when the game is over") };
    let me = result.vp[viewer.index()] as i32;
    me - result.vp[viewer.other().index()] as i32
}

/// Record a game, then replay it from the log alone.
fn record_and_replay(kingdom: Kingdom, seed: u64) -> State {
    let mut events = Vec::new();
    let mut rng = Rng::new(seed);
    let mut picker = Rng::new(seed ^ 1);
    let rules = Rules::default();
    let mut s = kingdom.start(rules, &mut Recorder { inner: &mut rng, events: &mut events }).expect("valid kingdom");
    while let Some(d) = s.decision() {
        let legal = s.legal();
        let c = legal.as_slice()[picker.below(legal.len() as u32) as usize];
        events.push(Event::Choice { actor: d.actor, choice: c });
        s.step(c, &mut Recorder { inner: &mut rng, events: &mut events }).expect("legal");
    }
    let log = GameLog { kingdom, rules, unlogged_draws: [false; Player::COUNT], fallback_seed: 0, events };
    let replayed = replay(&log).expect("a recorded game replays");
    assert_eq!(replayed, s);
    replayed
}

/// The Rust side of the batched training loop: one call steps every game once and writes into
/// caller-owned arrays (NumPy arrays in the Python binding).
fn batched(n: usize, steps: usize) {
    let pool =
        UniformKingdom { pool: KINGDOM.iter().map(|name| dominion_engine::CardId::by_name(name).unwrap()).collect() };
    let mut env = VecEnv::new(n, 7, Rules::default(), Box::new(pool));
    let mut obs = vec![0.0; n * Observation::FEATURES];
    let mut mask = vec![0u8; n * Choice::SPACE];
    let (mut actor, mut kind) = (vec![0u8; n], vec![0u32; n]);
    let (mut reward, mut done) = (vec![0.0f32; n], vec![0u8; n]);
    let mut out = Buffers {
        obs: &mut obs,
        mask: &mut mask,
        actor: &mut actor,
        kind: &mut kind,
        reward: &mut reward,
        done: &mut done,
    };
    env.reset(&mut out).expect("shapes match");
    let mut actions = vec![0u16; n];
    for _ in 0..steps {
        for (i, a) in actions.iter_mut().enumerate() {
            let row = &out.mask[i * Choice::SPACE..(i + 1) * Choice::SPACE];
            *a = row.iter().position(|&m| m == 1).expect("every decision has a legal choice") as u16;
        }
        env.step(&actions, &mut out).expect("actions come from the mask");
    }
}

fn main() {
    let kingdom = Kingdom::from_names(&KINGDOM, &[]).expect("known names");
    let end = random_playout(&kingdom, 1).expect("valid kingdom");
    let mut rng = Rng::new(2);
    println!("{}", sampled_value(&end, Player::P0, &mut rng));
    record_and_replay(kingdom, 3);
    batched(64, 100);
}
