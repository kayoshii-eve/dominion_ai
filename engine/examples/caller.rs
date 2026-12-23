//! The caller's view of the engine (G4): a random playout, one iteration of a search over a
//! determinized state, a game recorded and replayed from its log, and many games stepped
//! together into arrays for two agents. Runs to its end and prints what it did.

use dominion_engine::{
    encode, random_kingdoms, replay, Buffers, Choice, Event, GameLog, Kingdom, Player, Recorder, Rng, Rules,
    SetupError, State, VecEnv, DEFAULT_TURN_LIMIT,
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

/// One step of search: copy the state and step the copy. `next` is any state, written over:
/// `clone_from` copies less than `*next = *node`, which gives the same.
fn child(node: &State, c: Choice, rng: &mut Rng, next: &mut State) {
    next.clone_from(node);
    next.step(c, rng).expect("chosen from node.legal()");
}

/// The points `viewer` ends ahead after `c`, in one random playout of a state dealt from
/// `viewer`'s observation. The sample holds no generator and none of the real game's hidden
/// cards, so it cannot read the real game's future.
fn sampled_value(real: &State, viewer: Player, c: Choice, rng: &mut Rng) -> i32 {
    let sample = real.observe(viewer).determinize(rng);
    let (mut s, mut next) = (sample, sample);
    child(&sample, c, rng, &mut s);
    while s.decision().is_some() {
        let legal = s.legal();
        let c = legal.as_slice()[rng.below(legal.len() as u32) as usize];
        child(&s, c, rng, &mut next);
        std::mem::swap(&mut s, &mut next);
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

/// Training: one call answers every game's decision and writes one row per game, built from the
/// deciding player's observation alone. Agent A answers the rows of its seat (`seat_a`), agent
/// B the others; both pick uniformly from the mask here. Returns games ended and A's wins.
/// `(games ended by the rules, games ended at the turn limit, games agent A won)`: a game cut off
/// at the limit was not ended by the rules, so it is in neither of the other counts.
fn batched(n: usize, calls: usize, seed: u64) -> (usize, usize, usize) {
    let mut env =
        VecEnv::new(n, seed, Rules::default(), Box::new(random_kingdoms()), DEFAULT_TURN_LIMIT).expect("n > 0");
    let (mut obs, mut mask) = (vec![0i16; n * encode::LEN], vec![false; n * Choice::SPACE]);
    let (mut seat, mut seat_a, mut game, mut done) = (vec![0u8; n], vec![0u8; n], vec![0u64; n], vec![false; n]);
    let (mut score, mut outcome, mut ended_game, mut ended_seat_a) =
        (vec![0i16; 2 * n], vec![0i8; 2 * n], vec![0u64; n], vec![0u8; n]);
    let mut ended_limit = vec![false; n];
    let (mut ended_card, mut ended_supply) = (vec![0; n * encode::KINDS], vec![0; n * encode::KINDS]);
    let mut ended_trash = vec![0; n * encode::KINDS];
    let mut out = Buffers {
        obs: &mut obs,
        mask: &mut mask,
        seat: &mut seat,
        seat_a: &mut seat_a,
        game: &mut game,
        done: &mut done,
        score: &mut score,
        outcome: &mut outcome,
        ended_game: &mut ended_game,
        ended_seat_a: &mut ended_seat_a,
        ended_limit: &mut ended_limit,
        ended_card: &mut ended_card,
        ended_supply: &mut ended_supply,
        ended_trash: &mut ended_trash,
    };
    env.reset(&mut out).expect("random kingdoms set up");
    let mut agents = [Rng::new(seed ^ 0xa), Rng::new(seed ^ 0xb)];
    let (mut ended, mut limited, mut a_won) = (0, 0, 0);
    for _ in 0..calls {
        let actions: Vec<u16> = (0..n)
            .map(|i| {
                let agent = &mut agents[(out.seat[i] != out.seat_a[i]) as usize];
                let legal: Vec<usize> = (0..Choice::SPACE).filter(|&c| out.mask[i * Choice::SPACE + c]).collect();
                legal[agent.below(legal.len() as u32) as usize] as u16
            })
            .collect();
        env.step(&actions, &mut out).expect("answers from the masks");
        for i in (0..n).filter(|&i| out.done[i]) {
            if out.ended_limit[i] {
                limited += 1;
                continue;
            }
            ended += 1;
            a_won += (out.outcome[2 * i + out.ended_seat_a[i] as usize] == 1) as usize;
        }
    }
    (ended, limited, a_won)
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

    let (ended, limited, a_won) = batched(16, 2000, 4);
    assert!(ended > 0, "2,000 calls end some of 16 games");
    println!(
        "batched: 16 games, 2000 calls, {ended} games ended, {limited} cut off at the turn limit, agent A won {a_won}"
    );
}
