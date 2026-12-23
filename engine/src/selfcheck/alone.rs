//! One game of a run played alone and printed step by step (`examples/selfcheck.rs`).

use super::*;

/// The value as text, with each card by its name.
fn named(value: &impl std::fmt::Debug) -> String {
    let text = format!("{value:?}");
    let mut parts = text.split("CardId(");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (n, rest) = part.split_once(')').expect("a card number and its bracket");
        out += CardId(n.parse().expect("a card number")).name();
        out += rest;
    }
    out
}

/// Prints one step, taken on a copy of the state and the generator with every act kept in the
/// log, so the game that is judged runs as it does in `run`. The choice is printed before the
/// step: a step that panics still shows it.
fn print_step(s: &State, c: Choice, chance: &Capped) {
    let d = s.decision().expect("a decision to answer");
    let (mut after, mut watched) = (*s, Watched { inner: *chance, journal: Journal::default() });
    let choice = match c {
        Choice::Card(card) => card.name().to_string(),
        other => format!("{other:?}"),
    };
    println!("turn {} {:?} {} {choice}", s.turn.number, d.actor, kind_name(d));
    after.step_with(c, &mut watched, &mut Steps::measuring()).expect("a choice from the legal list");
    let log: Vec<String> = watched.journal.in_order_seen_by(Player::P0).iter().map(named).collect();
    let hands = [Player::P0, Player::P1].map(|p| after.size(Loc::Hand(p)));
    let next = after.decision().map(|d| format!("{:?} {}", d.actor, kind_name(d)));
    println!("  hands {hands:?} {}\n  next {next:?}", log.join(" "));
}

/// Plays game `g` of `cfg`'s run alone. A game that fails is played again with each step
/// printed up to the failure. Returns whether it failed.
pub fn game_alone(cfg: &Config, g: u64) -> bool {
    let quiet = catch_unwind(AssertUnwindSafe(|| play_one(cfg, g, CHECKS, &mut |_, _, _| {}).failure.is_some()));
    if matches!(quiet, Ok(false)) {
        println!("game {g} agent={:?} passes", cfg.agent);
        return false;
    }
    let kingdom = random_kingdom_of(&mut Rng::new(seeds(cfg.seed, g).1), cfg.pool);
    let (piles, landscapes) = (kingdom.piles.as_slice(), kingdom.landscapes.as_slice());
    println!("game {g} agent={:?} kingdom {} with {}", cfg.agent, named(&piles), named(&landscapes));
    let game = play_one(cfg, g, CHECKS, &mut print_step);
    if let Some((_, e)) = game.failure {
        println!("game {g}: {e}");
    }
    true
}
