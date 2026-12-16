//! The observation check: complete games as the self-check plays them, and after every step
//! each player's observation sent through determinization and observed again; from some
//! decisions a determinized state played to its end; at the end of each game its log replayed,
//! whole and with one draw in three left out. Then the two-world check: pairs of games that the
//! viewer cannot tell apart, whose observations must be equal, and that differ as soon as the
//! viewer can tell them apart. A later unit folds this into the self-check.

use std::collections::BTreeMap;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::chance::{Chance, DrawEvent, DrawKind, DrawPick, FateDeck, Rng};
use crate::decision::{Asker, Choice, Decision, GameResult, Legal};
use crate::ids::{CardId, Player, Slot};
use crate::log::{replay, Event, GameLog, Mismatch, Recorder};
use crate::selfcheck::{choose, random_kingdom, Agent, Capped};
use crate::state::{Rules, State};
use crate::turn::Phase;
use crate::zones::{Counts, Loc, DECK_CAP};

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub games: u64,
    pub seed: u64,
    pub agent: Agent,
    /// Turns after which a game is stopped and counted as capped.
    pub turn_cap: u16,
    /// Determinized playouts started from each game, at decisions drawn at random.
    pub playouts: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub agent: Option<Agent>,
    pub games: u64,
    pub capped: u64,
    pub steps: u64,
    /// Observations sent through `determinize` and observed again: one per player per state.
    pub round_trips: u64,
    /// Round trips at the viewer's own decision, where the determinized state's legal choices
    /// were compared with the real ones too.
    pub at_own_decision: u64,
    pub playouts: u64,
    pub playout_steps: u64,
    pub playouts_capped: u64,
    pub replays: u64,
    pub replays_equal: u64,
    /// Logs with every third draw left out, replayed with the game's own seed as the fallback.
    pub partial_replays: u64,
    pub partial_equal: u64,
    /// The same logs with another fallback seed: games that still ended equal, and games that
    /// stopped at a choice the different cards made illegal. Reported, not checked.
    pub other_seed_equal: u64,
    pub other_seed_choice_mismatch: u64,
    pub failures: u64,
    pub panics: u64,
    pub first_failure: Option<String>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "obscheck agent={:?} games={} capped={} steps={} round_trips={} at_own_decision={} failures={} panics={}",
            self.agent.unwrap_or(Agent::Uniform),
            self.games,
            self.capped,
            self.steps,
            self.round_trips,
            self.at_own_decision,
            self.failures,
            self.panics
        )?;
        writeln!(
            f,
            "playouts from determinized states={} steps={} capped={}",
            self.playouts, self.playout_steps, self.playouts_capped
        )?;
        write!(
            f,
            "replays={} equal={} partial_replays={} partial_equal={} other_seed_equal={} \
             other_seed_choice_mismatch={}",
            self.replays,
            self.replays_equal,
            self.partial_replays,
            self.partial_equal,
            self.other_seed_equal,
            self.other_seed_choice_mismatch
        )?;
        if let Some(e) = &self.first_failure {
            write!(f, "\nfirst_failure {e}")?;
        }
        Ok(())
    }
}

/// The seeds of game `g`: the chance source's, the agent's, and the determinizations'.
fn seeds(seed: u64, g: u64) -> (u64, u64, u64) {
    let mut r = Rng::new(seed ^ g.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x0b5e_c4ec);
    (r.next_u64(), r.next_u64(), r.next_u64())
}

/// The draw cap of a game, as the self-check sets it: every card in the game per turn.
fn cap(turn_cap: u16) -> u64 {
    (turn_cap as u64 + 2) * DECK_CAP as u64
}

/// The checks of one state as `viewer` sees it: the determinized state holds the same cards
/// (census) and breaks no zone invariant, its observation is the one it came from, and at the
/// viewer's own decision it offers the real legal choices, as does the observation.
fn round_trip(s: &State, viewer: Player, totals: &Counts, rng: &mut Rng) -> Result<bool, String> {
    let obs = s.observe(viewer);
    let det = obs.determinize(rng);
    if det.zones.census() != *totals {
        return Err(format!("P{} determinized: the census differs", viewer.index()));
    }
    if let Some(e) = det.zones.violation() {
        return Err(format!("P{} determinized: {e}", viewer.index()));
    }
    if det.observe(viewer) != obs {
        return Err(format!("P{} determinized: its observation differs from the one it came from", viewer.index()));
    }
    let own = s.decision().is_some_and(|d| d.actor == viewer);
    if own && (det.legal() != s.legal() || obs.legal() != Some(s.legal()) || det.decision() != s.decision()) {
        return Err(format!("P{} determinized: the legal choices differ at its own decision", viewer.index()));
    }
    Ok(own)
}

/// Plays a determinized state to its end with uniform choices, every step checked.
fn playout(mut s: State, totals: &Counts, seed: u64, turn_cap: u16, r: &mut Report) -> Result<(), String> {
    let mut chance = Capped::new(seed, cap(turn_cap));
    let mut agent = Rng::new(seed ^ 1);
    while let Some(d) = s.decision() {
        if s.turn.number > turn_cap {
            r.playouts_capped += 1;
            break;
        }
        let legal = s.legal();
        let c = choose(Agent::Uniform, d, &legal, &mut agent);
        s.step(c, &mut chance).map_err(|e| format!("playout: {e:?}"))?;
        r.playout_steps += 1;
        if s.zones.census() != *totals {
            return Err("playout: the census differs".to_string());
        }
        if let Some(e) = s.zones.violation() {
            return Err(format!("playout: {e}"));
        }
    }
    Ok(())
}

/// Every third draw of `events` left without its card.
fn every_third_draw_left_out(events: &[Event]) -> Vec<Event> {
    let mut n = 0;
    events
        .iter()
        .map(|&e| match e {
            Event::Drew { player, .. } => {
                n += 1;
                if n % 3 == 0 {
                    Event::Drew { player, card: None }
                } else {
                    e
                }
            }
            other => other,
        })
        .collect()
}

fn play_one(cfg: &Config, g: u64, r: &mut Report) -> Result<(), String> {
    let (chance_seed, agent_seed, det_seed) = seeds(cfg.seed, g);
    let mut agent = Rng::new(agent_seed);
    let mut det = Rng::new(det_seed);
    let kingdom = random_kingdom(&mut agent);
    let rules = Rules { auto_single: g % 2 == 0 };
    let mut chance = Capped::new(chance_seed, cap(cfg.turn_cap));
    let mut events = Vec::new();
    let mut s = kingdom
        .start(rules, &mut Recorder { inner: &mut chance, events: &mut events })
        .map_err(|e| format!("setup: {e:?}"))?;
    let totals = s.zones.census();
    let playout_at: Vec<u64> = (0..cfg.playouts).map(|_| agent.below(120) as u64).collect();
    let mut step = 0u64;
    loop {
        for p in [Player::P0, Player::P1] {
            r.round_trips += 1;
            r.at_own_decision += round_trip(&s, p, &totals, &mut det)? as u64;
        }
        let Some(d) = s.decision() else { break };
        if s.turn.number > cfg.turn_cap {
            r.capped += 1;
            return Ok(());
        }
        for _ in playout_at.iter().filter(|&&at| at == step) {
            let start = s.observe(d.actor).determinize(&mut det);
            if start.observe(d.actor) != s.observe(d.actor) {
                return Err("playout start: its observation differs".to_string());
            }
            r.playouts += 1;
            playout(start, &totals, det.next_u64(), cfg.turn_cap, r)?;
        }
        let legal = s.legal();
        let c = choose(cfg.agent, d, &legal, &mut agent);
        events.push(Event::Choice { actor: d.actor, choice: c });
        s.step(c, &mut Recorder { inner: &mut chance, events: &mut events }).map_err(|e| format!("{e:?}"))?;
        r.steps += 1;
        step += 1;
    }
    let log = GameLog { kingdom, rules, fallback_seed: chance_seed, events };
    r.replays += 1;
    match replay(&log) {
        Ok(end) if end == s => r.replays_equal += 1,
        other => return Err(format!("replay: {:?}", other.map(|_| "another final state"))),
    }
    let partial = GameLog { events: every_third_draw_left_out(&log.events), ..log };
    r.partial_replays += 1;
    match replay(&partial) {
        Ok(end) if end == s => r.partial_equal += 1,
        other => return Err(format!("replay with draws left out: {:?}", other.map(|_| "another final state"))),
    }
    match replay(&GameLog { fallback_seed: chance_seed ^ 0x5eed, ..partial }) {
        Ok(end) if end == s => r.other_seed_equal += 1,
        Err(Mismatch::Choice { .. }) => r.other_seed_choice_mismatch += 1,
        _ => {}
    }
    Ok(())
}

/// Plays `cfg.games` games and checks every step.
pub fn run(cfg: &Config) -> Report {
    let mut r = Report { agent: Some(cfg.agent), ..Report::default() };
    for g in 0..cfg.games {
        r.games += 1;
        match catch_unwind(AssertUnwindSafe(|| play_one(cfg, g, &mut r))) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                r.failures += 1;
                r.first_failure.get_or_insert_with(|| format!("game {g}: {e}"));
            }
            Err(e) => {
                r.panics += 1;
                let msg =
                    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|m| m.to_string()));
                r.first_failure.get_or_insert_with(|| format!("game {g}: panic {}", msg.unwrap_or_default()));
            }
        }
    }
    r
}

/// What the viewer can see of a game, read from the true state without `observe`: the decision
/// and, at the viewer's own decision, its legal choices; the turn, the extra turns, the
/// tokens, the pending effects, the landscapes, the Boons and Hexes, the result; every zone's
/// size; the public zones; the tops of the discard piles; the viewer's own hand and discard
/// pile; and of every deck, who has seen each position and the kind of those the viewer has
/// seen. The seen marks are left out on purpose: they are what is under test. Complete for the
/// cards the engine runs on main, whose only public chance outcomes are the tops of discard
/// piles; a card that shows a card from a hand and returns it needs its showing added here.
#[derive(PartialEq, Debug)]
struct Visible {
    decision: Option<Decision>,
    legal: Option<Legal>,
    result: Option<GameResult>,
    turn: crate::turn::Turn,
    extra: crate::turn::ExtraTurns,
    tokens: [crate::state::Tokens; Player::COUNT],
    pending: crate::state::Pending,
    landscapes: crate::state::Landscapes,
    fate: crate::state::FateDecks,
    sizes: Vec<u16>,
    public: Vec<u8>,
    tops: [Option<Slot>; Player::COUNT],
    own: Vec<u8>,
    decks: Vec<(bool, bool, bool, Option<Slot>)>,
}

fn visible(s: &State, viewer: Player) -> Visible {
    let players = [Player::P0, Player::P1];
    let mut sizes = Vec::new();
    let mut public = Vec::new();
    let mut decks = Vec::new();
    for p in players {
        for at in [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p)] {
            sizes.push(s.zones.size(at));
        }
        for at in [Loc::InPlay(p), Loc::Tavern(p), Loc::Aside(p), Loc::PossessedTrash(p)] {
            public.extend(s.kinds.slots().map(|k| s.zones.count(at, k)));
        }
        let deck = &s.zones.own[p.index()].deck;
        decks.extend(deck.cells[..deck.len as usize].iter().map(|c| match c.card() {
            Some((k, seen)) => (true, seen.by(Player::P0), seen.by(Player::P1), seen.by(viewer).then_some(k)),
            None => (false, false, false, None),
        }));
    }
    for at in [Loc::Supply, Loc::Trash] {
        public.extend(s.kinds.slots().map(|k| s.zones.count(at, k)));
    }
    let own = [Loc::Hand(viewer), Loc::Discard(viewer)]
        .into_iter()
        .flat_map(|at| s.kinds.slots().map(move |k| s.zones.count(at, k)))
        .collect();
    let decision = s.decision();
    Visible {
        decision,
        legal: decision.filter(|d| d.actor == viewer).map(|_| s.legal()),
        result: s.result,
        turn: s.turn,
        extra: s.extra,
        tokens: s.tokens,
        pending: s.pending,
        landscapes: s.landscapes,
        fate: s.fate,
        sizes,
        public,
        tops: players.map(|p| s.zones.own[p.index()].discard_top),
        own,
        decks,
    }
}

/// The chance of one world of a pair. The viewer's cards come from a stream both worlds share,
/// so the viewer's own history is the same in both; the other player's deck cards come from the
/// world's own stream, so their hand and deck differ; the card shown on top of the other
/// player's discard pile is the lowest kind discarded, so that a pair that differs only in
/// hidden cards often shows the same top and stays comparable.
struct WorldChance {
    viewer: Player,
    shared: Rng,
    own: Rng,
}

impl Chance for WorldChance {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        match (ev.player == self.viewer, ev.kind) {
            (true, _) => self.shared.card(ev),
            (false, DrawKind::Top) => ev.nth(0),
            (false, DrawKind::Deck) => self.own.card(ev),
        }
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        self.shared.fate(deck, remaining)
    }
}

#[derive(Clone, Debug, Default)]
pub struct TwoWorlds {
    pub pairs: u64,
    /// Steps at which the two worlds looked the same to the viewer and their observations were
    /// compared.
    pub compared: u64,
    pub equal: u64,
    /// Pairs that ended because the viewer could tell the worlds apart, and of those the ones
    /// whose observations differed there.
    pub told_apart: u64,
    pub observations_differ: u64,
    /// Pairs whose games both finished without the viewer telling them apart.
    pub finished: u64,
    /// Compared steps by decision kind and by whether the viewer was deciding.
    pub by_kind: BTreeMap<(String, bool), u64>,
    /// Cards named by the choice taken at a compared step.
    pub by_card: BTreeMap<CardId, u64>,
    pub first_failure: Option<String>,
}

impl fmt::Display for TwoWorlds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "two_worlds pairs={} compared={} equal={} told_apart={} observations_differ={} finished={}",
            self.pairs, self.compared, self.equal, self.told_apart, self.observations_differ, self.finished
        )?;
        let kinds: Vec<String> = self
            .by_kind
            .iter()
            .map(|((k, own), n)| format!("{k}{}={n}", if *own { "/viewer" } else { "/other" }))
            .collect();
        writeln!(f, "kinds {}", kinds.join(" "))?;
        let cards: Vec<String> = self.by_card.iter().map(|(c, n)| format!("{}={n}", c.name())).collect();
        write!(f, "cards {}", cards.join(" "))?;
        if let Some(e) = &self.first_failure {
            write!(f, "\nfirst_failure {e}")?;
        }
        Ok(())
    }
}

fn kind_name(d: &Decision) -> String {
    match d.kind.asker {
        Asker::Turn(phase) => format!("{phase:?}/{}", d.kind.step),
        Asker::Card(c) => format!("{}/{}", c.name(), d.kind.step),
    }
}

/// The choices legal in both worlds, in the first world's order.
fn common(a: &Legal, b: &Legal) -> Legal {
    let mut out = Legal::EMPTY;
    for &c in a.as_slice().iter().filter(|&&c| b.contains(c)) {
        out.push(c);
    }
    out
}

/// The other player's choice among those legal in both worlds. Playing every Treasure at once
/// would play hands that differ, so Treasures are played one by one; buys follow the agent.
fn other_choice(pick: Agent, d: Decision, legal: &Legal, rng: &mut Rng) -> Choice {
    match d.kind.asker {
        Asker::Turn(Phase::Treasure | Phase::Action) => {
            let plays: Vec<Choice> =
                legal.as_slice().iter().copied().filter(|c| matches!(c, Choice::Card(_))).collect();
            if plays.is_empty() || rng.below(8) == 0 {
                Choice::Stop
            } else {
                plays[rng.below(plays.len() as u32) as usize]
            }
        }
        _ => choose(pick, d, legal, rng),
    }
}

/// `pairs` pairs of games. Each pair has one kingdom, one rule set and one viewer, and the
/// same choices are taken in both worlds: the viewer's from its legal list, the other player's
/// from the choices legal in both worlds. At every step the two states are read with `visible`;
/// while they agree the observations must be equal, and at the first step where they do not,
/// the observations must differ.
pub fn two_worlds(pairs: u64, seed: u64) -> TwoWorlds {
    let mut r = TwoWorlds::default();
    for i in 0..pairs {
        r.pairs += 1;
        let mut agent = Rng::new(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let kingdom = random_kingdom(&mut agent);
        let rules = Rules { auto_single: i % 4 == 3 };
        let viewer = if i % 2 == 0 { Player::P0 } else { Player::P1 };
        let pick = if i % 3 == 0 { Agent::Uniform } else { Agent::Greedy };
        let shared = Rng::new(agent.next_u64());
        let mut ca = WorldChance { viewer, shared, own: Rng::new(agent.next_u64()) };
        let mut cb = WorldChance { viewer, shared, own: Rng::new(agent.next_u64()) };
        let mut a = kingdom.start(rules, &mut ca).expect("a kingdom setup runs");
        let mut b = kingdom.start(rules, &mut cb).expect("a kingdom setup runs");
        loop {
            if visible(&a, viewer) != visible(&b, viewer) {
                r.told_apart += 1;
                if a.observe(viewer) != b.observe(viewer) {
                    r.observations_differ += 1;
                } else {
                    r.first_failure
                        .get_or_insert_with(|| format!("pair {i}: the viewer can tell, the observations agree"));
                }
                break;
            }
            r.compared += 1;
            if a.observe(viewer) == b.observe(viewer) {
                r.equal += 1;
            } else {
                r.first_failure.get_or_insert_with(|| format!("pair {i}: the observations tell apart two worlds"));
                break;
            }
            let Some(d) = a.decision() else {
                r.finished += 1;
                break;
            };
            if a.turn.number > 400 {
                break;
            }
            let legal = common(&a.legal(), &b.legal());
            let c = if d.actor == viewer {
                choose(pick, d, &legal, &mut agent)
            } else {
                other_choice(pick, d, &legal, &mut agent)
            };
            *r.by_kind.entry((kind_name(&d), d.actor == viewer)).or_default() += 1;
            if let Choice::Card(id) = c {
                *r.by_card.entry(id).or_default() += 1;
            }
            a.step(c, &mut ca).expect("legal in both worlds");
            b.step(c, &mut cb).expect("legal in both worlds");
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::id;
    use crate::selfcheck::KINGDOM_CARDS;

    /// Acceptance 2 of the observation unit: at least 100,000 compared steps over at least 1,000
    /// pairs, every decision kind with each player deciding, every card the engine runs named
    /// by a choice, and at every first visible difference the observations differ.
    /// `cargo test --release -- --nocapture two_worlds` prints the report.
    #[test]
    fn two_worlds_the_viewer_cannot_tell_apart_observe_the_same() {
        let r = two_worlds(1_200, 0x2_0bd5);
        println!("{r}");
        assert_eq!(r.first_failure, None, "{r}");
        assert!(r.pairs >= 1_000 && r.compared >= 100_000, "{r}");
        assert_eq!(r.equal, r.compared, "{r}");
        assert_eq!(r.observations_differ, r.told_apart, "{r}");
        for phase in [Phase::Action, Phase::Treasure, Phase::Buy] {
            for own in [true, false] {
                let n = r.by_kind.get(&(format!("{phase:?}/0"), own)).copied().unwrap_or(0);
                assert!(n >= 1_000, "{phase:?} with the viewer deciding {own}: {n}\n{r}");
            }
        }
        let base = [id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::DUCHY, id::PROVINCE, id::CURSE];
        for c in base.into_iter().chain(KINGDOM_CARDS.iter().map(|n| CardId::by_name(n).expect("a card"))) {
            assert!(
                r.by_card.get(&c).copied().unwrap_or(0) >= 100,
                "{} named {:?} times\n{r}",
                c.name(),
                r.by_card.get(&c)
            );
        }
    }

    /// A short run of the observation check in a debug build. The CI check runs the release
    /// example over more games.
    #[test]
    fn obscheck_runs_clean_for_both_agents() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 12, seed: 3, agent, turn_cap: 400, playouts: 2 });
            println!("{r}");
            assert_eq!((r.failures, r.panics), (0, 0), "{r}");
            assert_eq!((r.replays_equal, r.partial_equal), (r.replays, r.partial_replays), "{r}");
            assert!(r.replays > 0 && r.playouts > 0, "{r}");
        }
    }
}
