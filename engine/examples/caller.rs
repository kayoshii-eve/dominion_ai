//! The caller's view of the engine (G4): a random playout, one iteration of a search over a
//! determinized state, and a game recorded and replayed from its log. Runs to its end and prints
//! what it did. The batched stepper's example comes back with the batch unit, which owns the
//! observation's numeric encoding.

use dominion_engine::{replay, Choice, Event, GameLog, Kingdom, Player, Recorder, Rng, Rules, SetupError, State};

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

/// The points `viewer` ends ahead after `c`, in one random playout of a state dealt from
/// `viewer`'s observation. The sample holds no generator and none of the real game's hidden
/// cards, so it cannot read the real game's future.
fn sampled_value(real: &State, viewer: Player, c: Choice, rng: &mut Rng) -> i32 {
    let sample = real.observe(viewer).determinize(rng);
    let mut s = child(&sample, c, rng);
    while s.decision().is_some() {
        let legal = s.legal();
        let next = legal.as_slice()[rng.below(legal.len() as u32) as usize];
        s = child(&s, next, rng);
    }
    let Some(result) = s.status().over() else { unreachable!("the loop ends when the game is over") };
    result.vp[viewer.index()] as i32 - result.vp[viewer.other().index()] as i32
}

/// A flat Monte Carlo choice at the real game's decision: every legal choice tried on
/// `samples` determinized states.
fn search(real: &State, samples: u32, rng: &mut Rng) -> (Choice, f64) {
    let actor = real.decision().expect("a decision").actor;
    let view = real.observe(actor);
    let legal = view.legal().expect("the actor sees its legal choices");
    let mean = |c: Choice, rng: &mut Rng| {
        (0..samples).map(|_| sampled_value(real, actor, c, rng) as f64).sum::<f64>() / samples as f64
    };
    let scored: Vec<(Choice, f64)> = legal.as_slice().iter().map(|&c| (c, mean(c, rng))).collect();
    scored.into_iter().fold((Choice::Stop, f64::MIN), |best, x| if x.1 > best.1 { x } else { best })
}

/// Record a game, then replay it from the log alone, whole and with every other draw left out
/// (the fallback, seeded as the game was, deals those again).
fn record_and_replay(kingdom: Kingdom, seed: u64) -> (State, usize) {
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
    let log = GameLog { kingdom, rules, fallback_seed: seed, events };
    assert_eq!(replay(&log).expect("a recorded game replays"), s);
    let mut n = 0;
    let events = log
        .events
        .iter()
        .map(|&e| match e {
            Event::Drew { player, .. } => {
                n += 1;
                if n % 2 == 0 {
                    Event::Drew { player, card: None }
                } else {
                    e
                }
            }
            other => other,
        })
        .collect();
    let partial = GameLog { events, ..log };
    assert_eq!(replay(&partial).expect("a log with draws left out replays"), s);
    (s, partial.events.len())
}

fn main() {
    let kingdom = Kingdom::from_names(&KINGDOM, &[]).expect("known names");
    let end = random_playout(&kingdom, 1).expect("valid kingdom");
    let result = end.status().over().expect("the playout ran to the end");
    println!("playout: turns={} vp={:?} winner={:?}", result.turns, result.vp, result.winner);

    let mut rng = Rng::new(2);
    let mut real = kingdom.start(Rules::default(), &mut rng).expect("valid kingdom");
    for _ in 0..40 {
        let legal = real.legal();
        let c = legal.as_slice()[rng.below(legal.len() as u32) as usize];
        real.step(c, &mut rng).expect("legal");
    }
    let d = real.decision().expect("the game goes past 40 decisions");
    let (best, value) = search(&real, 20, &mut rng);
    println!("search: P{} at {:?}, best choice {best:?}, mean points ahead {value:.2}", d.actor.index(), d.kind);

    let (replayed, events) = record_and_replay(kingdom, 3);
    let result = replayed.status().over().expect("the replayed game is over");
    println!("record and replay: {events} events, equal final state, turns={}", result.turns);
}
