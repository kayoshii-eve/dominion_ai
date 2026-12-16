//! The self-check: complete games between simple agents over kingdoms drawn from the cards the
//! run loop runs, with the census, the zone invariants and the setup bounds checked after every
//! step, and a replay check of seeds and recorded choices.
//!
//! The turn cap is a property of this check, not a rule of the engine: a game that reaches it
//! is stopped and counted as capped.

use std::collections::BTreeMap;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::chance::{Chance, DrawEvent, DrawPick, FateDeck, Rng};
use crate::decision::{Asker, Choice, Decision, Legal};
use crate::frame::{Measure, Steps};
use crate::ids::{id, info, CardId, Player, Types};
use crate::setup::Kingdom;
use crate::state::{Rules, State};
use crate::turn::{Phase, TreasureAnswer};
use crate::zones::{Loc, DECK_CAP};

/// The kingdom cards the run loop runs. A self-check kingdom is a non-empty subset of them:
/// the rulebook asks for ten kingdom piles (Dominion2nd p.3), and no more kinds run yet.
pub const KINGDOM_CARDS: [&str; 5] = ["Village", "Smithy", "Festival", "Laboratory", "Market"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Agent {
    /// Every legal choice equally likely.
    Uniform,
    /// Buys the most expensive card it can afford, plays every Treasure at once, plays an
    /// Action whenever it can, and chooses uniformly elsewhere.
    Greedy,
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub games: u64,
    pub seed: u64,
    pub agent: Agent,
    /// Turns after which a game is stopped and counted as capped.
    pub turn_cap: u16,
}

/// Highest values over all games, beside the bounds setup derived for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Maxima {
    pub stack: usize,
    pub stack_bound: usize,
    pub records: usize,
    pub pinned: usize,
    pub pinned_bound: usize,
    pub pending: usize,
    pub pending_bound: usize,
    pub deck: usize,
    pub cards: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub agent: Option<Agent>,
    pub games: u64,
    /// Calls to `State::step`: every decision the engine returned.
    pub steps: u64,
    /// The steps whose decision had two or more legal choices. Games alternate
    /// `Rules::auto_single` on and off, so the forced decisions of the games with it off are
    /// steps and not decisions.
    pub decisions: u64,
    pub turns: u64,
    pub capped: u64,
    pub panics: u64,
    pub census_failures: u64,
    pub invariant_failures: u64,
    pub first_failure: Option<String>,
    /// Plays per card, counted from the choices that play cards.
    pub plays: BTreeMap<CardId, u64>,
    pub wins: [u64; Player::COUNT],
    pub ties: u64,
    pub maxima: Maxima,
}

impl Report {
    pub fn failures(&self) -> u64 {
        self.panics + self.census_failures + self.invariant_failures
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.maxima;
        writeln!(
            f,
            "selfcheck agent={:?} games={} steps={} decisions={} turns={} capped={} panics={} census_failures={} \
             invariant_failures={}",
            self.agent.unwrap_or(Agent::Uniform),
            self.games,
            self.steps,
            self.decisions,
            self.turns,
            self.capped,
            self.panics,
            self.census_failures,
            self.invariant_failures
        )?;
        let plays: Vec<String> = self.plays.iter().map(|(c, n)| format!("{}={n}", c.name())).collect();
        writeln!(f, "plays {}", plays.join(" "))?;
        writeln!(f, "results p0_wins={} p1_wins={} ties={}", self.wins[0], self.wins[1], self.ties)?;
        write!(
            f,
            "maxima stack={} stack_bound={} in_play_records={} pinned_records={} pinned_bound={} pending={} \
             pending_bound={} deck={} cards_in_game={}",
            m.stack, m.stack_bound, m.records, m.pinned, m.pinned_bound, m.pending, m.pending_bound, m.deck, m.cards
        )?;
        if let Some(e) = &self.first_failure {
            write!(f, "\nfirst_failure {e}")?;
        }
        Ok(())
    }
}

/// A non-empty subset of `KINGDOM_CARDS`, each subset equally likely.
pub fn random_kingdom(rng: &mut Rng) -> Kingdom {
    let mask = 1 + rng.below((1 << KINGDOM_CARDS.len()) - 1);
    let names: Vec<&str> =
        KINGDOM_CARDS.iter().enumerate().filter(|(i, _)| mask >> i & 1 != 0).map(|(_, n)| *n).collect();
    Kingdom::from_names(&names, &[]).expect("the cards the run loop runs")
}

/// `Rng` that hands out at most a fixed number of cards. A game that never ends loops inside
/// the run loop, where no step returns to the caller, but it keeps drawing; past the cap a draw
/// panics with a message, so the game fails instead of hanging. The cap belongs to the tests
/// and the self-check, not to the engine's rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Capped {
    rng: Rng,
    cap: u64,
    drawn: u64,
}

impl Capped {
    pub(crate) fn new(seed: u64, cap: u64) -> Capped {
        Capped { rng: Rng::new(seed), cap, drawn: 0 }
    }

    /// The cap for a self-check game: in this unit no card goes back to a deck during a turn,
    /// so a player draws at most every card in the game per turn (`DECK_CAP`); the setup draws
    /// and the turn the cap stops in are the two turns added.
    fn for_turns(seed: u64, turn_cap: u16) -> Capped {
        Capped::new(seed, (turn_cap as u64 + 2) * DECK_CAP as u64)
    }

    /// A unit test's source: the games tests build by hand last a few turns, far below 10,000
    /// draws.
    #[cfg(test)]
    pub(crate) fn test(seed: u64) -> Capped {
        Capped::new(seed, 10_000)
    }
}

impl Chance for Capped {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        assert!(self.drawn < self.cap, "{} cards drawn and the game goes on: a game that does not end", self.cap);
        self.drawn += 1;
        self.rng.card(ev)
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        self.rng.fate(deck, remaining)
    }
}

/// The seeds of game `g`: the chance source's and the agent's, apart.
fn seeds(seed: u64, g: u64) -> (u64, u64) {
    let mut r = Rng::new(seed ^ g.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    (r.next_u64(), r.next_u64())
}

/// The agent's choice at `d`.
pub fn choose(agent: Agent, d: Decision, legal: &Legal, rng: &mut Rng) -> Choice {
    let all = legal.as_slice();
    let uniform = |rng: &mut Rng| all[rng.below(all.len() as u32) as usize];
    if agent == Agent::Uniform {
        return uniform(rng);
    }
    match d.kind.asker {
        Asker::Turn(Phase::Buy) if d.kind.step == 0 => {
            let cost = |c: &Choice| match *c {
                Choice::Card(id) => info(id).cost.map_or(-1, |c| c.coins as i32),
                _ => -1,
            };
            let best = all.iter().map(cost).max().unwrap_or(-1);
            let top: Vec<Choice> = all.iter().copied().filter(|c| cost(c) == best).collect();
            top[rng.below(top.len() as u32) as usize]
        }
        Asker::Turn(Phase::Treasure) if d.kind.step == 0 => {
            let all_mode = Choice::Mode(TreasureAnswer::PLAY_ALL_MODE);
            if legal.contains(all_mode) {
                all_mode
            } else {
                Choice::Stop
            }
        }
        Asker::Turn(Phase::Action) if d.kind.step == 0 && all.len() > 1 => {
            let plays: Vec<Choice> = all.iter().copied().filter(|&c| c != Choice::Stop).collect();
            plays[rng.below(plays.len() as u32) as usize]
        }
        _ => uniform(rng),
    }
}

/// The cards a choice plays: an Action or a Treasure by name, or every Treasure in hand that
/// "play all" plays.
fn plays_of(s: &State, d: Decision, c: Choice, out: &mut BTreeMap<CardId, u64>) {
    let p = d.subject;
    match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(Phase::Action | Phase::Treasure | Phase::Night), 0, Choice::Card(id)) => {
            *out.entry(id).or_default() += 1;
        }
        (Asker::Turn(Phase::Treasure), 0, Choice::Mode(TreasureAnswer::PLAY_ALL_MODE)) => {
            for k in s.kinds.slots() {
                let safe = s.behavior_of(k, crate::state::Whose::Player(p)).autoplay() == crate::card::Autoplay::Safe;
                if safe && info(s.id(k)).types.has(Types::TREASURE) {
                    let n = s.zones.count(Loc::Hand(p), k) as u64;
                    if n > 0 {
                        *out.entry(s.id(k)).or_default() += n;
                    }
                }
            }
        }
        _ => {}
    }
}

/// The plays counted from a choice against the engine's own count of plays this turn, when the
/// step stayed in one turn.
fn plays_match(s: &State, before: &crate::turn::Turn, plays: &BTreeMap<CardId, u64>) -> Option<(Failure, String)> {
    if s.turn.number != before.number {
        return None;
    }
    s.kinds.slots().find_map(|k| {
        let engine = (s.turn.played.get(k) - before.played.get(k)) as u64;
        let counted = plays.get(&s.id(k)).copied().unwrap_or(0);
        (engine != counted)
            .then(|| (Failure::Invariant, format!("{} played {engine} times, counted {counted}", s.id(k).name())))
    })
}

/// Victory points recounted from the cards each player has, with the printed values of the
/// cards the run loop runs, for comparison with the engine's result.
fn recount(s: &State) -> [i16; Player::COUNT] {
    let value = |c: CardId| match c {
        c if c == id::ESTATE => 1,
        c if c == id::DUCHY => 3,
        c if c == id::PROVINCE => 6,
        c if c == id::CURSE => -1,
        _ => 0,
    };
    [Player::P0, Player::P1].map(|p| s.zones.owned(p).iter().map(|(k, n)| value(s.id(k)) * n as i16).sum())
}

/// What one game found.
struct Game {
    steps: u64,
    decisions: u64,
    capped: bool,
    failure: Option<(Failure, String)>,
    plays: BTreeMap<CardId, u64>,
    end: Option<State>,
    measure: Measure,
    bounds: (usize, usize, usize),
    cards: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Failure {
    Census,
    Invariant,
}

/// The checks after every step: the census against the setup totals, the zone invariants, the
/// stack bound, no pending effect past its bound, no selection left over (no kind the run loop
/// runs picks a set), and a decision with a legal choice.
fn check(s: &State, totals: &crate::zones::Counts, bounds: (usize, usize, usize)) -> Option<(Failure, String)> {
    if s.zones.census() != *totals {
        return Some((Failure::Census, "the census differs from the setup totals".to_string()));
    }
    let broken = s.zones.violation().or_else(|| {
        let (stack_bound, pending_bound, _) = bounds;
        if s.stack.len() > stack_bound {
            Some(format!("stack {} past its bound {stack_bound}", s.stack.len()))
        } else if s.pending.len() > pending_bound {
            Some(format!("{} pending entries past the bound {pending_bound}", s.pending.len()))
        } else if [Player::P0, Player::P1].iter().any(|&p| s.zones.selected(p).total() > 0) {
            Some("a selection outlived its pick".to_string())
        } else if s.decision().is_some() && s.legal().is_empty() {
            Some("a decision with no legal choice".to_string())
        } else {
            None
        }
    });
    broken.map(|e| (Failure::Invariant, e))
}

/// The checks at the end of a game: the engine's points against a recount from the cards, and
/// the pinned in-play records measured against their bound.
fn check_end(s: &State, measure: &Measure, pinned_bound: usize) -> Option<(Failure, String)> {
    let recounted = s.status().over().map(|r| r.vp).filter(|&vp| vp != recount(s));
    if let Some(vp) = recounted {
        return Some((Failure::Invariant, format!("result {vp:?}, recount {:?}", recount(s))));
    }
    (measure.pinned > pinned_bound)
        .then(|| (Failure::Invariant, format!("{} pinned records past the bound {pinned_bound}", measure.pinned)))
}

fn play_one(cfg: &Config, g: u64) -> Game {
    let (chance_seed, agent_seed) = seeds(cfg.seed, g);
    let mut chance = Capped::for_turns(chance_seed, cfg.turn_cap);
    let mut agent = Rng::new(agent_seed);
    let kingdom = random_kingdom(&mut agent);
    let rules = Rules { auto_single: g % 2 == 0 };
    let bounds = (kingdom.stack_bound(), kingdom.pending_bound(), kingdom.pinned_bound());
    let mut s = kingdom.start(rules, &mut chance).expect("a kingdom of cards the run loop runs");
    let totals = s.zones.census();
    let mut steps = Steps::measuring();
    let mut game = Game {
        steps: 0,
        decisions: 0,
        capped: false,
        failure: check(&s, &totals, bounds),
        plays: BTreeMap::new(),
        end: None,
        measure: Measure::default(),
        bounds,
        cards: totals.total() as usize,
    };
    while game.failure.is_none() {
        let Some(d) = s.decision() else { break };
        if s.turn.number > cfg.turn_cap {
            game.capped = true;
            break;
        }
        let legal = s.legal();
        let c = choose(cfg.agent, d, &legal, &mut agent);
        let mut plays = BTreeMap::new();
        plays_of(&s, d, c, &mut plays);
        let before = s.turn;
        s.step_with(c, &mut chance, &mut steps).expect("a choice from the legal list");
        game.steps += 1;
        game.decisions += (legal.len() >= 2) as u64;
        game.failure = check(&s, &totals, bounds).or_else(|| plays_match(&s, &before, &plays));
        for (c, n) in plays {
            *game.plays.entry(c).or_default() += n;
        }
    }
    game.measure = steps.measured().unwrap_or_default();
    if game.failure.is_none() {
        game.failure = check_end(&s, &game.measure, bounds.2);
    }
    game.end = Some(s);
    game
}

/// Plays `cfg.games` games and checks every step.
pub fn run(cfg: &Config) -> Report {
    let mut r = Report { agent: Some(cfg.agent), ..Report::default() };
    for g in 0..cfg.games {
        r.games += 1;
        let game = match catch_unwind(AssertUnwindSafe(|| play_one(cfg, g))) {
            Ok(game) => game,
            Err(e) => {
                r.panics += 1;
                let msg =
                    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|m| m.to_string()));
                r.first_failure.get_or_insert_with(|| format!("game {g}: panic {}", msg.unwrap_or_default()));
                continue;
            }
        };
        r.steps += game.steps;
        r.decisions += game.decisions;
        r.capped += game.capped as u64;
        if let Some((kind, e)) = game.failure {
            match kind {
                Failure::Census => r.census_failures += 1,
                Failure::Invariant => r.invariant_failures += 1,
            }
            r.first_failure.get_or_insert_with(|| format!("game {g}: {e}"));
        }
        for (c, n) in game.plays {
            *r.plays.entry(c).or_default() += n;
        }
        if let Some(end) = &game.end {
            r.turns += end.turn.number as u64;
            match end.status().over().map(|o| o.winner) {
                Some(Some(p)) => r.wins[p.index()] += 1,
                Some(None) => r.ties += 1,
                None => {}
            }
        }
        let (m, x) = (&mut r.maxima, game.measure);
        m.stack = m.stack.max(x.stack);
        m.records = m.records.max(x.records);
        m.pinned = m.pinned.max(x.pinned);
        m.pending = m.pending.max(x.pending);
        m.deck = m.deck.max(x.deck);
        m.cards = m.cards.max(game.cards);
        m.stack_bound = m.stack_bound.max(game.bounds.0);
        m.pending_bound = m.pending_bound.max(game.bounds.1);
        m.pinned_bound = m.pinned_bound.max(game.bounds.2);
    }
    r
}

#[derive(Clone, Debug, Default)]
pub struct ReplayReport {
    pub games: u64,
    /// Games whose replay from the seed and the recorded choices ended in a state equal to the
    /// original's.
    pub replays_equal: u64,
    /// Games in which, at a decision drawn at random, a copy stepped with the original's choice
    /// ended equal to the original stepped with it, and a copy stepped with another choice and
    /// played to its end left the original equal to a copy saved before.
    pub copies_independent: u64,
    pub first_failure: Option<String>,
}

impl fmt::Display for ReplayReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "replay games={} replays_equal={} copies_independent={}",
            self.games, self.replays_equal, self.copies_independent
        )?;
        if let Some(e) = &self.first_failure {
            write!(f, "\nfirst_failure {e}")?;
        }
        Ok(())
    }
}

/// Plays a copy of `s` from its decision to the end or the turn cap: `first`, then uniform
/// choices.
fn play_copy(mut s: State, mut chance: Capped, first: Choice, rng: &mut Rng, turn_cap: u16) {
    s.step(first, &mut chance).expect("legal");
    while let Some(d) = s.decision() {
        if s.turn.number > turn_cap {
            break;
        }
        let legal = s.legal();
        s.step(choose(Agent::Uniform, d, &legal, rng), &mut chance).expect("legal");
    }
}

/// For each game: play it while recording the choices. At one decision drawn at random, step a
/// copy of the state and the chance source with the original's choice, and compare it with the
/// original after its own step; and play another copy to its end from another choice, then
/// compare the original with a copy saved before. Finally replay the seed and the choices and
/// compare the end states.
pub fn replay_check(cfg: &Config) -> ReplayReport {
    let mut r = ReplayReport::default();
    for g in 0..cfg.games {
        r.games += 1;
        let (chance_seed, agent_seed) = seeds(cfg.seed, g);
        let mut agent = Rng::new(agent_seed);
        let kingdom = random_kingdom(&mut agent);
        let rules = Rules { auto_single: g % 2 == 0 };
        let mut chance = Capped::for_turns(chance_seed, cfg.turn_cap);
        let mut s = kingdom.start(rules, &mut chance).expect("a kingdom of cards the run loop runs");
        let fork_at = agent.below(64) as u64;
        let mut choices = Vec::new();
        let mut independent = true;
        while let Some(d) = s.decision() {
            if s.turn.number > cfg.turn_cap {
                break;
            }
            let legal = s.legal();
            let c = choose(cfg.agent, d, &legal, &mut agent);
            let same = (choices.len() as u64 == fork_at).then(|| {
                let saved = s;
                let other = legal.as_slice().iter().copied().find(|&o| o != c).unwrap_or(c);
                play_copy(s, chance, other, &mut Rng::new(agent_seed ^ 1), cfg.turn_cap);
                independent &= s == saved;
                let (mut copy, mut copy_chance) = (s, chance);
                copy.step(c, &mut copy_chance).expect("legal");
                (copy, copy_chance)
            });
            choices.push(c);
            s.step(c, &mut chance).expect("legal");
            if let Some(same) = same {
                independent &= (s, chance) == same;
            }
        }
        let mut again_chance = Capped::for_turns(chance_seed, cfg.turn_cap);
        let mut again = kingdom.start(rules, &mut again_chance).expect("the same kingdom");
        for &c in &choices {
            if again.step(c, &mut again_chance).is_err() {
                break;
            }
        }
        if again == s {
            r.replays_equal += 1;
        } else {
            r.first_failure.get_or_insert_with(|| format!("game {g}: the replay ended in another state"));
        }
        if independent {
            r.copies_independent += 1;
        } else {
            r.first_failure.get_or_insert_with(|| format!("game {g}: a copy and the original parted"));
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;
    use crate::ids::Slot;
    use crate::turn::{score, About, EngineFrame, When, Window};
    use crate::zones::Counts;

    type Bounds = (usize, usize, usize);

    /// A game of the base piles and Village at its first decision, its census as the setup
    /// totals, and its bounds.
    fn fixture() -> (State, Counts, Bounds) {
        let k = Kingdom::from_names(&["Village"], &[]).expect("runs");
        let s = k.start(Rules::default(), &mut Capped::test(3)).expect("setup");
        (s, s.zones.census(), (k.stack_bound(), k.pending_bound(), k.pinned_bound()))
    }

    fn slot(s: &State, c: CardId) -> Slot {
        s.slot_of(c).expect("in the game")
    }

    fn failed(f: Option<(Failure, String)>, kind: Failure, says: &str) {
        let (k, e) = f.unwrap_or_else(|| panic!("no failure reported; expected one that says {says:?}"));
        assert_eq!(k, kind, "{e}");
        assert!(e.contains(says), "{e:?} does not say {says:?}");
    }

    /// A short run of each agent in a debug build, every step checked: no panic, no broken
    /// census or invariant, and the stack within its bound. The CI check runs the release
    /// example over thousands of games. `cargo test -- --nocapture selfcheck` prints the reports.
    #[test]
    fn selfcheck_runs_clean_for_both_agents() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 50, seed: 7, agent, turn_cap: 400 });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            assert!(r.maxima.stack <= r.maxima.stack_bound, "{r}");
            assert!(r.games > r.capped, "{r}");
        }
    }

    #[test]
    fn replays_end_equal_and_copies_are_independent() {
        let r = replay_check(&Config { games: 50, seed: 11, agent: Agent::Uniform, turn_cap: 400 });
        println!("{r}");
        assert_eq!((r.replays_equal, r.copies_independent), (r.games, r.games), "{r}");
    }

    /// The baseline of the tests below: a state as setup left it passes every check.
    #[test]
    fn the_checks_pass_a_state_as_setup_left_it() {
        let (s, totals, bounds) = fixture();
        assert_eq!(check(&s, &totals, bounds), None);
        assert_eq!(check_end(&s, &Measure::default(), bounds.2), None);
    }

    /// The census: a state whose zones hold the cards of another kingdom, ten Smithies more.
    #[test]
    fn the_check_reports_a_census_that_differs_from_the_setup_totals() {
        let (mut s, totals, bounds) = fixture();
        let other = Kingdom::from_names(&["Village", "Smithy"], &[]).expect("runs");
        s.zones = other.start(Rules::default(), &mut Capped::test(3)).expect("setup").zones;
        failed(check(&s, &totals, bounds), Failure::Census, "census");
    }

    #[test]
    fn the_check_reports_a_zone_invariant_broken() {
        let (mut s, totals, bounds) = fixture();
        let estate = slot(&s, id::ESTATE);
        s.zones.break_discard_top(Player::P1, estate);
        failed(check(&s, &totals, bounds), Failure::Invariant, "discard top");
    }

    /// The stack bound: at the bound passes, one frame past it fails. The same for pending
    /// entries.
    #[test]
    fn the_check_reports_a_stack_or_pending_table_past_its_bound() {
        let (mut s, totals, (_, _, pinned)) = fixture();
        let depth = s.stack.len();
        assert_eq!(check(&s, &totals, (depth, 0, pinned)), None);
        failed(check(&s, &totals, (depth - 1, 0, pinned)), Failure::Invariant, "past its bound");
        s.pending.add(Player::P0, When::StartOfTurn, true, None, None);
        assert_eq!(check(&s, &totals, (depth, 1, pinned)), None);
        failed(check(&s, &totals, (depth, 0, pinned)), Failure::Invariant, "pending entries past the bound");
    }

    #[test]
    fn the_check_reports_a_selection_left_over() {
        let (mut s, totals, bounds) = fixture();
        let copper = slot(&s, id::COPPER);
        s.zones.select(Loc::Hand(Player::P0), copper);
        failed(check(&s, &totals, bounds), Failure::Invariant, "selection");
    }

    /// A window with nothing in it asks with no legal choice; the run loop closes such a window,
    /// so a state paused at one is broken.
    #[test]
    fn the_check_reports_a_decision_with_no_legal_choice() {
        let (mut s, totals, bounds) = fixture();
        s.stack.push(Frame::Engine(EngineFrame::Window(Window::new(When::StartOfTurn, Player::P0, About::Nothing))));
        assert!(s.decision().is_some() && s.legal().is_empty());
        failed(check(&s, &totals, (s.stack.len(), bounds.1, bounds.2)), Failure::Invariant, "no legal choice");
    }

    /// The plays counted from the choices against the engine's own count: a Copper played and
    /// counted once passes; counted none or twice fails.
    #[test]
    fn the_play_count_check_reports_a_mismatch() {
        let (mut s, _, _) = fixture();
        let d = s.decision().expect("the first decision");
        assert_eq!(d.kind.asker, Asker::Turn(Phase::Treasure));
        let before = s.turn;
        let c = Choice::Card(id::COPPER);
        let mut plays = BTreeMap::new();
        plays_of(&s, d, c, &mut plays);
        s.step(c, &mut Capped::test(4)).expect("a Copper is in the first hand");
        assert_eq!(plays_match(&s, &before, &plays), None);
        for wrong in [0, 2] {
            plays.insert(id::COPPER, wrong);
            failed(plays_match(&s, &before, &plays), Failure::Invariant, "Copper played 1 times");
        }
    }

    /// The end checks: a result whose points differ from the recount fails, and so do pinned
    /// records past their bound.
    #[test]
    fn the_end_check_reports_a_wrong_score_and_pinned_records_past_the_bound() {
        let (mut s, _, (_, _, pinned)) = fixture();
        let mut r = score(&s);
        s.result = Some(r);
        assert_eq!(check_end(&s, &Measure::default(), pinned), None);
        r.vp[1] += 1;
        s.result = Some(r);
        failed(check_end(&s, &Measure::default(), pinned), Failure::Invariant, "recount");
        s.result = Some(score(&s));
        let measure = Measure { pinned: pinned + 1, ..Measure::default() };
        failed(check_end(&s, &measure, pinned), Failure::Invariant, "pinned records past the bound");
    }

    /// The step cap of the tests: a game in which no one ever buys does not end, and it fails
    /// at the draw cap with a message instead of running on.
    #[test]
    #[should_panic(expected = "a game that does not end")]
    fn a_game_that_never_ends_stops_at_the_draw_cap() {
        let mut chance = Capped::new(5, 1_000);
        let mut s = Kingdom::from_names(&[], &[]).expect("runs").start(Rules::default(), &mut chance).expect("setup");
        for _ in 0..10_000 {
            s.step(Choice::Stop, &mut chance).expect("Stop is always legal here");
        }
    }
}
