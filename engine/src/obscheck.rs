//! The observation check: complete games as the self-check plays them, and after every step
//! each player's observation sent through determinization and observed again; from some
//! decisions a determinized state played to its end; at the end of each game its log replayed,
//! whole and with one draw in three left out. Then the two-world check: pairs of games that the
//! viewer cannot tell apart, whose observations must be equal, and that differ as soon as the
//! viewer can tell them apart. A later unit folds this into the self-check.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::chance::{Chance, DrawEvent, DrawKind, DrawPick, FateDeck, Rng};
use crate::decision::{Asker, Choice, Decision, Illegal, Legal};
use crate::frame::{Answered, Frame, Hidden, Holds, Paused, Steps};
use crate::ids::{id, info, CardId, Player, Slot, Types, BOONS, HEXES};
use crate::log::{replay, Event, GameLog, Mismatch, Recorder};
use crate::observe::{Observation, Zone};
use crate::par;
use crate::selfcheck::{choose, random_kingdom_of, random_kingdom_with, split_pool, with_ways, Agent, Capped};
use crate::state::{Heir, Rules, State};
use crate::turn::{About, EngineFrame, GainTo, Moved, Phase, Step, TakeTo, TurnKind, When, Window};
use crate::view::{shows_choice, Entry, Journal, Watched};
use crate::zones::{Cell, Counts, Deck, Group, Loc, Move, Seen, DECK_CAP};

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub games: u64,
    pub seed: u64,
    pub agent: Agent,
    /// Turns after which a game is stopped and counted as capped.
    pub turn_cap: u16,
    /// Determinized playouts started from each game, at decisions drawn at random.
    pub playouts: u64,
    /// The kingdom cards the games' kingdoms are drawn from.
    pub pool: &'static [&'static str],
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
    /// The same logs with another fallback seed: games that still ended equal, and where the
    /// others stopped: a logged card the sampled deck did not hold (`Mismatch::Draw`), a
    /// logged choice the different cards made illegal (`Mismatch::Choice`), a logged event of
    /// another kind than the one due (`Mismatch::Event`), or anything else. Reported, not
    /// checked.
    pub other_seed_equal: u64,
    pub other_seed_draw: u64,
    pub other_seed_choice: u64,
    pub other_seed_event: u64,
    pub other_seed_otherwise: u64,
    pub failures: u64,
    pub panics: u64,
    pub first_failure: Option<String>,
}

impl Report {
    /// Adds the report of the games after this one's: every count is a sum, and the first
    /// failure stays the earlier one's.
    fn absorb(&mut self, later: Report) {
        let Report {
            agent: _,
            games,
            capped,
            steps,
            round_trips,
            at_own_decision,
            playouts,
            playout_steps,
            playouts_capped,
            replays,
            replays_equal,
            partial_replays,
            partial_equal,
            other_seed_equal,
            other_seed_draw,
            other_seed_choice,
            other_seed_event,
            other_seed_otherwise,
            failures,
            panics,
            first_failure,
        } = later;
        self.games += games;
        self.capped += capped;
        self.steps += steps;
        self.round_trips += round_trips;
        self.at_own_decision += at_own_decision;
        self.playouts += playouts;
        self.playout_steps += playout_steps;
        self.playouts_capped += playouts_capped;
        self.replays += replays;
        self.replays_equal += replays_equal;
        self.partial_replays += partial_replays;
        self.partial_equal += partial_equal;
        self.other_seed_equal += other_seed_equal;
        self.other_seed_draw += other_seed_draw;
        self.other_seed_choice += other_seed_choice;
        self.other_seed_event += other_seed_event;
        self.other_seed_otherwise += other_seed_otherwise;
        self.failures += failures;
        self.panics += panics;
        if self.first_failure.is_none() {
            self.first_failure = first_failure;
        }
    }

    /// The example's verdict on one agent's games: a check failed or panicked, a log did not
    /// replay to its game's end, or a game was neither replayed nor stopped at the turn cap.
    pub fn failed(&self) -> bool {
        self.failures + self.panics > 0
            || self.replays_equal != self.replays
            || self.partial_equal != self.partial_replays
            || self.replays + self.capped != self.games
    }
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
        writeln!(
            f,
            "replays={} equal={} partial_replays={} partial_equal={}",
            self.replays, self.replays_equal, self.partial_replays, self.partial_equal
        )?;
        write!(
            f,
            "other_seed equal={} stopped_at_draw={} stopped_at_choice={} stopped_at_event={} otherwise={}",
            self.other_seed_equal,
            self.other_seed_draw,
            self.other_seed_choice,
            self.other_seed_event,
            self.other_seed_otherwise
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

/// The kingdom of game or pair `i`: every third one holds Possession when the pool has it, which
/// random agents seldom buy otherwise; the others are ten of the pool.
fn kingdom_of(i: u64, rng: &mut Rng, pool: &[&str]) -> crate::setup::Kingdom {
    if i % 3 == 1 {
        random_kingdom_with(rng, pool, "Possession")
    } else {
        random_kingdom_of(rng, pool)
    }
}

/// The draw cap of a game, as the self-check sets it: every card in the game per turn.
fn cap(turn_cap: u16) -> u64 {
    (turn_cap as u64 + 2) * DECK_CAP as u64
}

/// The observation's readers account for every card of the game: for each kind, the cards
/// `known` places in some zone, Way of the Mouse's card and the cards under the Estate tokens, the
/// Ruins that nobody has seen,
/// and the cards `unknown` leaves unplaced add up to the census,
/// and the unplaced cards fill exactly the places of the other player's hand, deck, discard pile
/// and face-down mat and set-aside cards that `size` counts and `known` does not. A reader that encodes an observation sees one
/// consistent picture.
fn accounts_for_every_card(s: &State, obs: &Observation, totals: &Counts) -> Result<(), String> {
    let (v, o) = (obs.viewer(), obs.viewer().other());
    let mut zones = vec![Zone::Supply, Zone::Trash];
    for p in [Player::P0, Player::P1] {
        zones.extend([
            Zone::Hand(p),
            Zone::Deck(p),
            Zone::Discard(p),
            Zone::InPlay(p),
            Zone::Tavern(p),
            Zone::IslandMat(p),
            Zone::VillageMat(p),
            Zone::Stranded(p),
            Zone::Waiting(p),
            Zone::Aside(p),
            Zone::PossessedTrash(p),
        ]);
    }
    let mut unplaced = 0u16;
    let sure = s.zones.surely_in_supply();
    for k in s.kinds.slots() {
        let c = s.id(k);
        // The copies of a Ruins that can lie face down in the pile, or were never dealt to it.
        let in_doubt = u16::from(s.count(Loc::Supply, k) - sure.get(k));
        let tokens = [Player::P0, Player::P1].iter().filter(|&&p| obs.inherited(p) == Some(Some(c))).count() as u16;
        let placed: u16 =
            zones.iter().map(|&z| u16::from(obs.known(z, c))).sum::<u16>() + u16::from(obs.mouse() == Some(c)) + tokens;
        if placed + in_doubt + u16::from(obs.unknown(c)) != u16::from(totals.get(k)) {
            return Err(format!(
                "P{} observes {placed} {} placed and {} unplaced of {}",
                v.index(),
                c.name(),
                obs.unknown(c),
                totals.get(k)
            ));
        }
        unplaced += u16::from(obs.unknown(c));
    }
    let places: u16 =
        [Zone::Hand(o), Zone::Deck(o), Zone::Discard(o), Zone::VillageMat(o), Zone::Waiting(o), Zone::Stranded(o)]
            .into_iter()
            .map(|z| obs.size(z) - s.kinds.slots().map(|k| u16::from(obs.known(z, s.id(k)))).sum::<u16>())
            .sum();
    if places != unplaced {
        return Err(format!("P{} observes {places} places it cannot fill and {unplaced} unplaced cards", v.index()));
    }
    Ok(())
}

/// Checks each frame field a state declares as a drawn card: it names a card that has the
/// declared types and is in its owner's hand. A sample that leaves a field the observation
/// masked unfilled holds a card that is not in the hand, and no observation of it shows that,
/// because the observation hides the field again.
struct DrawnFields<'a> {
    s: &'a State,
    err: Option<String>,
}

impl Hidden for DrawnFields<'_> {
    fn drawn(&mut self, owner: Player, types: Types, card: &mut Slot) {
        let kind = self.s.id(*card);
        let right_types = self.s.types_of(*card).has(types);
        let in_hand = self.s.count(Loc::Hand(owner), *card) > 0;
        if self.err.is_none() && !(right_types && in_hand) {
            self.err = Some(format!(
                "a drawn card of the frame stack is {} (declared types held: {right_types}, in P{}'s hand: {in_hand})",
                kind.name(),
                owner.index()
            ));
        }
    }

    fn unreached(&mut self, _what: &'static str) {}
}

fn drawn_fields_are_cards_in_hand(s: &State) -> Result<(), String> {
    let mut check = DrawnFields { s, err: None };
    let mut stack = s.stack;
    for f in stack.as_mut_slice() {
        f.hidden(&mut check);
    }
    check.err.map_or(Ok(()), Err)
}

/// The checks of one state as `viewer` sees it: the observation accounts for every card, the
/// determinized state holds the same cards (census) and breaks no zone invariant, each drawn
/// field of its frames is a card of its declared types in its owner's hand, the cards that go back
/// to a pile of several kinds were played in the real order, its observation is the one it came from, and at the viewer's own decision it offers the real legal choices, as
/// does the observation.
fn round_trip(s: &State, viewer: Player, totals: &Counts, rng: &mut Rng) -> Result<bool, String> {
    round_trip_with(s, viewer, totals, rng, |obs, rng| obs.determinize(rng))
}

/// `round_trip` with the sampler given, so that a test can hand it a wrong one.
fn round_trip_with(
    s: &State,
    viewer: Player,
    totals: &Counts,
    rng: &mut Rng,
    sample: impl Fn(&Observation, &mut Rng) -> State,
) -> Result<bool, String> {
    let obs = s.observe(viewer);
    if obs.unreached() > 0 {
        return Err(format!(
            "P{} observes a frame field it may not know that the observation left in place",
            viewer.index()
        ));
    }
    accounts_for_every_card(s, &obs, totals)?;
    let det = sample(&obs, rng);
    if det.zones.census() != *totals {
        return Err(format!("P{} determinized: the census differs", viewer.index()));
    }
    if let Some(e) = det.zones.violation() {
        return Err(format!("P{} determinized: {e}", viewer.index()));
    }
    drawn_fields_are_cards_in_hand(&det).map_err(|e| format!("P{} determinized: {e}", viewer.index()))?;
    if !det.zones.play_order().eq(s.zones.play_order()) {
        return Err(format!("P{} determinized: the order of play differs", viewer.index()));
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

/// The checks `play_one` calls, as values, so that a test can put in one that fails and see the
/// failure counted (the second review of pull request 18, suggestion 1).
#[derive(Clone, Copy)]
struct Checks {
    round_trip: fn(&State, Player, &Counts, &mut Rng) -> Result<bool, String>,
    /// A playout's first state, sampled from `real`, observes as `real` for the viewer.
    start: fn(&State, &State, Player) -> Result<(), String>,
    playout: fn(State, &Counts, u64, u16, &mut Report) -> Result<(), String>,
    /// A log replays to the game's final state, whole and with draws left out.
    replay: fn(&GameLog, &State) -> Result<(), String>,
    partial: fn(&GameLog, &State) -> Result<(), String>,
}

const CHECKS: Checks = Checks { round_trip, start: starts_as, playout, replay: replays_to, partial: replays_to };

fn starts_as(real: &State, start: &State, viewer: Player) -> Result<(), String> {
    if start.observe(viewer) == real.observe(viewer) {
        Ok(())
    } else {
        Err("its observation differs".to_string())
    }
}

fn replays_to(log: &GameLog, end: &State) -> Result<(), String> {
    match replay(log) {
        Ok(x) if x == *end => Ok(()),
        other => Err(format!("{:?}", other.map(|_| "another final state"))),
    }
}

fn play_one(cfg: &Config, g: u64, r: &mut Report, checks: Checks) -> Result<(), String> {
    let (chance_seed, agent_seed, det_seed) = seeds(cfg.seed, g);
    let mut agent = Rng::new(agent_seed);
    let mut det = Rng::new(det_seed);
    let kingdom = kingdom_of(g, &mut agent, cfg.pool);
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
            r.at_own_decision += (checks.round_trip)(&s, p, &totals, &mut det)? as u64;
        }
        let Some(d) = s.decision() else { break };
        if s.turn.number > cfg.turn_cap {
            r.capped += 1;
            return Ok(());
        }
        for _ in playout_at.iter().filter(|&&at| at == step) {
            let start = s.observe(d.actor).determinize(&mut det);
            (checks.start)(&s, &start, d.actor).map_err(|e| format!("playout start: {e}"))?;
            r.playouts += 1;
            (checks.playout)(start, &totals, det.next_u64(), cfg.turn_cap, r)?;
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
    (checks.replay)(&log, &s).map_err(|e| format!("replay: {e}"))?;
    r.replays_equal += 1;
    let partial = GameLog { events: every_third_draw_left_out(&log.events), ..log };
    r.partial_replays += 1;
    (checks.partial)(&partial, &s).map_err(|e| format!("replay with draws left out: {e}"))?;
    r.partial_equal += 1;
    *match replay(&GameLog { fallback_seed: chance_seed ^ 0x5eed, ..partial }) {
        Ok(end) if end == s => &mut r.other_seed_equal,
        Err(Mismatch::Draw { .. }) => &mut r.other_seed_draw,
        Err(Mismatch::Choice { .. }) => &mut r.other_seed_choice,
        Err(Mismatch::Event { .. }) => &mut r.other_seed_event,
        _ => &mut r.other_seed_otherwise,
    } += 1;
    Ok(())
}

/// Plays `cfg.games` games and checks every step, on `par::threads()` threads: the report is the
/// one a single thread would build.
pub fn run(cfg: &Config) -> Report {
    run_with(cfg, CHECKS, par::threads())
}

fn run_with(cfg: &Config, checks: Checks, threads: usize) -> Report {
    let ranges = par::ranges(cfg.games, threads);
    let mut r = Report { agent: Some(cfg.agent), ..Report::default() };
    for part in par::map(&ranges, threads, |range| run_range(cfg, checks, range)) {
        r.absorb(part);
    }
    r
}

/// The games of `range`. A game's counts reach the report as far as it got, also when it failed
/// or panicked, and the next game starts from nothing the last one left.
fn run_range(cfg: &Config, checks: Checks, range: Range<u64>) -> Report {
    let mut r = Report { agent: Some(cfg.agent), ..Report::default() };
    for g in range {
        r.games += 1;
        match catch_unwind(AssertUnwindSafe(|| play_one(cfg, g, &mut r, checks))) {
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

/// What the viewer can see of the zones, read from the true state without `observe`: the
/// decision and, at the viewer's own decision, its legal choices; every zone's size; the public
/// zones; the tops of the discard piles; the viewer's own hand, discard pile, Native Village mat
/// and set-aside cards; and of every deck and of the cards that wait set aside, who has seen each
/// and the kind of those the viewer has seen. The last are the engine's own marks, so a difference
/// in them alone is no evidence that the viewer can tell (`Visible::but_the_marks`). The seen marks
/// of hands, discard piles and that mat are left out on purpose: they are what is under test. What a
/// step showed and then hid again (a card revealed and returned, a hand shown, cards revealed
/// and discarded) is read apart, from the steps themselves (`step_seen`), and the public
/// counters by `counter_differing`.
#[derive(PartialEq, Debug)]
struct Visible {
    decision: Option<Decision>,
    /// The event the open window's question is about, and whose turn to answer: a decision a game
    /// stopped at shows both players what is asked (Q-0012), and one kind of question serves every
    /// window of a phase (a trash inside the window of the turn's start). Last, at the other
    /// player's decision only, what else of the stopped decision the observation shows: how many
    /// windows of the same move wait below, and what the open window is about with the landscapes
    /// that have acted in it (which card's trash it is: a card the other player holds or not
    /// decides how long each window stays open). At the viewer's own decision these would tell the
    /// viewer something of the other's hand, so they are not read there and a difference is a leak.
    /// No window below the top is read but to count those of the same move.
    event: Option<(When, Player, Stopped)>,
    legal: Option<Legal>,
    sizes: Vec<u16>,
    public: Vec<u8>,
    tops: [Option<Slot>; Player::COUNT],
    own: Vec<u8>,
    decks: Vec<(bool, bool, bool, Option<Slot>)>,
    /// Sorted: which of two cards of a group the viewer has not seen is which does not show.
    waiting: Vec<(Group, bool, bool, Option<Slot>)>,
}

/// At the other player's decision: the windows of the same move that wait below, and the top
/// window's `about` and `used_landscapes`. At the viewer's own: 0 and `None`.
type Stopped = (usize, Option<(About, u8)>);

impl Visible {
    /// Whether two worlds look the same but for the marks of the decks and of the cards that wait.
    fn but_the_marks(&self, other: &Visible) -> bool {
        let Visible { decision, event, legal, sizes, public, tops, own, decks: _, waiting } = self;
        let groups = |w: &[(Group, bool, bool, Option<Slot>)]| w.iter().map(|w| w.0).collect::<Vec<_>>();
        (decision, event, legal, sizes, public, tops, own)
            == (&other.decision, &other.event, &other.legal, &other.sizes, &other.public, &other.tops, &other.own)
            && groups(waiting) == groups(&other.waiting)
    }
}

fn visible(s: &State, viewer: Player) -> Visible {
    let players = [Player::P0, Player::P1];
    let mut sizes = Vec::new();
    let mut public = Vec::new();
    let mut decks = Vec::new();
    for p in players {
        for at in [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::VillageMat(p), Loc::Stranded(p)] {
            sizes.push(s.zones.size(at));
        }
        for at in [Loc::InPlay(p), Loc::Tavern(p), Loc::IslandMat(p), Loc::Aside(p), Loc::PossessedTrash(p)] {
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
    for column in s.zones.columns() {
        // Over cards that lie face down only the top one is public by where it lies. What was public
        // before lies under it in both worlds, so a card that the engine knows too early differs.
        let shuffled = column.last().is_some_and(|&k| s.zones.face_down(k).0 > 0);
        let shown = if shuffled { &column[column.len() - 1..] } else { column };
        public.extend(shown.iter().map(|k| k.index() as u8));
    }
    public.extend(s.kinds.slots().map(|k| s.zones.face_down(k).0));
    public.extend(s.zones.play_order().map(|(_, k)| k.index() as u8));
    let mut own: Vec<u8> = [Loc::Hand(viewer), Loc::Discard(viewer), Loc::VillageMat(viewer), Loc::Stranded(viewer)]
        .into_iter()
        .flat_map(|at| s.kinds.slots().map(move |k| s.zones.count(at, k)))
        .collect();
    let waits = |p: Player| {
        let of = s.zones.waiting.as_slice().iter().filter(move |w| w.group.owner() == p);
        of.filter_map(|w| w.card.card().map(|(k, _)| k.index() as u8))
    };
    own.extend(waits(viewer));
    // While P1's turn is controlled, P1's hand and the cards picked so far are open to the
    // controller (Dominion-Alchemy-Rules p.5).
    let other = viewer.other();
    if s.turn.kind == TurnKind::Possessed && s.turn.player == other && s.turn.controller == viewer {
        own.extend(s.kinds.slots().map(|k| s.zones.count(Loc::Hand(other), k)));
        own.extend(s.kinds.slots().map(|k| s.zones.selected(other).get(k)));
        own.extend(s.kinds.slots().map(|k| s.zones.count(Loc::VillageMat(other), k)));
        own.extend(s.kinds.slots().map(|k| s.zones.count(Loc::Stranded(other), k)));
        own.extend(waits(other));
    }
    let mut waiting: Vec<_> = (s.zones.waiting.as_slice().iter())
        .filter_map(|w| w.card.card().map(|(k, seen)| (w.group, k, seen)))
        .map(|(g, k, seen)| (g, seen.by(Player::P0), seen.by(Player::P1), seen.by(viewer).then_some(k)))
        .collect();
    waiting.sort_unstable();
    let decision = s.decision();
    let event = match s.stack.last() {
        Some(Frame::Engine(EngineFrame::Window(w))) => decision.map(|d| {
            // The other player saw only the top one of cards discarded together, so how many more
            // of them will ask is not shown. Read from the pile and not from the engine's mark on the
            // window: while a copy there is one the viewer has not seen, this may be it.
            let discards = w.when == When::Discard;
            let unseen = |g: &Window| match g.about {
                About::Moved(m) if discards && m.by.player() != viewer => {
                    let pile = &s.zones.own[m.by.player().index()];
                    pile.discard.get(m.card) > pile.discard_seen.get(m.card)
                }
                _ => false,
            };
            let theirs = d.actor != viewer;
            let waiting = if theirs { w.group(s).filter(|g| !unseen(g)).count() } else { 0 };
            // The window on top shows its card once the viewer has seen a copy of it discarded, but
            // not whether more wait below, nor whether this one is a copy the viewer did not see.
            let asked = match w.about {
                About::Moved(m) if discards && m.by.player() != viewer => {
                    let seen = s.zones.own[m.by.player().index()].discard_seen.get(m.card) > 0;
                    seen.then_some(About::Moved(Moved { more: false, by: m.by.shown(), ..m }))
                }
                about => Some(about),
            };
            let asked = asked.filter(|_| theirs).map(|about| (about, w.used_landscapes));
            (w.when, w.player, (waiting, asked))
        }),
        // Which of the waiting effects is asked about: they are named one after another aloud.
        Some(Frame::Engine(EngineFrame::WhichFirst(w))) => {
            decision.map(|_| (When::StartOfTurn, w.group.owner(), (w.group.number().into(), None)))
        }
        _ => None,
    };
    Visible {
        decision,
        event,
        legal: decision.filter(|d| d.actor == viewer).map(|_| s.legal()),
        sizes,
        public,
        tops: players.map(|p| s.zones.own[p.index()].discard_top),
        own,
        decks,
        waiting,
    }
}

/// The first public counter on which two states differ: the turn, the extra turns, the tokens,
/// the pending effects, the landscapes, the Boons and Hexes, the result. Each changes only
/// through public events, so two worlds whose zones look the same to the viewer agree on every
/// one; a difference is a hidden card read into a public field, which the observation copies.
/// One field of the pending effects is no public one: which card a Haven of the other player holds.
/// It is taken out, and how many effects and shares there are is compared as it is.
fn counter_differing(a: &State, b: &State, viewer: Player) -> Option<&'static str> {
    let [pending_a, pending_b] = [a, b].map(|s| {
        let mut pending = s.pending;
        pending.hide_aside(viewer.other());
        pending
    });
    [
        ("turn", a.turn != b.turn),
        ("extra", a.extra != b.extra),
        ("tokens", a.tokens != b.tokens),
        ("pending", pending_a != pending_b),
        ("landscapes", a.landscapes != b.landscapes),
        ("fate", a.fate != b.fate),
        ("result", a.result != b.result),
    ]
    .into_iter()
    .find_map(|(field, differs)| differs.then_some(field))
}

/// The chance of one world of a pair. The viewer's cards come from a stream both worlds share,
/// so the viewer's own history is the same in both; the other player's deck cards come from the
/// world's own stream, so their hand and deck differ; the card shown on top of the other
/// player's discard pile is the lowest kind discarded, so that a pair that differs only in
/// hidden cards often shows the same top and stays comparable. In half of the pairs the cards turned
/// up on a shuffled pile come from the world's own stream too: those worlds differ in what lies under
/// the top, and the viewer may tell them apart only when it is turned up.
#[derive(Clone)]
struct WorldChance {
    viewer: Player,
    shared: Rng,
    own: Rng,
    piles_differ: bool,
}

impl WorldChance {
    /// The chances of the two worlds of a pair, seeded from `agent`.
    fn pair(viewer: Player, agent: &mut Rng) -> (WorldChance, WorldChance) {
        let seed = agent.next_u64();
        let mut world = || WorldChance {
            viewer,
            shared: Rng::new(seed),
            own: Rng::new(agent.next_u64()),
            piles_differ: seed & 1 == 1,
        };
        (world(), world())
    }
}

impl Chance for WorldChance {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        match (ev.player == self.viewer, ev.kind) {
            (_, DrawKind::Pile) if self.piles_differ => self.own.card(ev),
            (true, _) | (_, DrawKind::Pile) => self.shared.card(ev),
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
    /// The check that built the pairs: `two_worlds` or `sampled_worlds`.
    pub check: &'static str,
    pub pairs: u64,
    /// Pairs whose two worlds were different states at their first step.
    pub differ_at_start: u64,
    /// Decisions the game of each pair had played before its worlds were sampled, summed over
    /// the pairs (0 for `two_worlds`, which starts at the setup).
    pub depth: u64,
    /// Steps at which the two worlds looked the same to the viewer and their observations were
    /// compared.
    pub compared: u64,
    pub equal: u64,
    /// Pairs that ended because the viewer could tell the worlds apart, and of those the ones
    /// whose observations differed there, and the ones whose observations agreed because the only
    /// difference was cards shown on their way to a discard pile that a shuffle in the same step
    /// put into the deck (`forgotten`).
    pub told_apart: u64,
    pub observations_differ: u64,
    pub forgotten: u64,
    /// Of the forgotten ones, the pairs that only the cards Famine shuffled back excuse. Printed
    /// only when there is one.
    pub forgotten_by_famine: u64,
    /// Pairs that ended on a public counter that differed while the zones the viewer sees were
    /// equal: each is a failure.
    pub counters_differ: u64,
    /// Pairs whose games both finished without the viewer telling them apart.
    pub finished: u64,
    /// Steps at which the other player's legal choices differed between the worlds, so each
    /// world took a choice of its own (`step_both`).
    pub own_choices: u64,
    /// Pairs in which, at such a step, no two choices kept what the viewer reads equal: each
    /// world then took one at random, and the pair went on.
    pub unmatched: u64,
    /// Compared steps inside possessed turns, with the viewer as the possessor and as the
    /// possessed player, and inside Outpost turns.
    pub possessed_compared: [u64; 2],
    pub outpost_compared: u64,
    /// Pairs told apart inside a possessed turn, with the viewer as the possessor (worlds that
    /// differ in cards the possessor sees, such as the possessed hand) and as the possessed
    /// player.
    pub possessed_told_apart: [u64; 2],
    /// Compared steps by decision kind and by whether the viewer was deciding.
    pub by_kind: BTreeMap<(String, bool), u64>,
    /// Cards named by the choice taken at a compared step.
    pub by_card: BTreeMap<CardId, u64>,
    /// Compared steps whose choice played the card, by whether the viewer played it.
    pub plays: BTreeMap<(CardId, bool), u64>,
    /// Of those, the steps in which Throne Room played the card.
    pub throned: BTreeMap<(CardId, bool), u64>,
    /// Compared steps after the first at which the viewer's logs of the step (`PlayerLog`
    /// entries) were compared: equal at each, or the pair fails.
    pub logs_compared: u64,
    pub first_failure: Option<String>,
}

impl TwoWorlds {
    /// Every compared step equal, every pair told apart with differing observations or with
    /// only forgotten cards between them, no counter difference, no other failure.
    pub fn clean(&self) -> bool {
        self.first_failure.is_none()
            && self.equal == self.compared
            && self.observations_differ + self.forgotten == self.told_apart
            && self.counters_differ == 0
    }
}

impl fmt::Display for TwoWorlds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} pairs={} differ_at_start={} depth={} compared={} equal={} told_apart={} observations_differ={} \
             forgotten={} counters_differ={} finished={} own_choices={} unmatched={} logs_compared={}",
            self.check,
            self.pairs,
            self.differ_at_start,
            self.depth,
            self.compared,
            self.equal,
            self.told_apart,
            self.observations_differ,
            self.forgotten,
            self.counters_differ,
            self.finished,
            self.own_choices,
            self.unmatched,
            self.logs_compared
        )?;
        if self.forgotten_by_famine > 0 {
            writeln!(f, "forgotten_by_famine={}", self.forgotten_by_famine)?;
        }
        writeln!(
            f,
            "extra_turns compared_possessed_as_possessor={} compared_possessed_as_possessed={} compared_outpost={} \
             told_apart_possessed_as_possessor={} told_apart_possessed_as_possessed={}",
            self.possessed_compared[0],
            self.possessed_compared[1],
            self.outpost_compared,
            self.possessed_told_apart[0],
            self.possessed_told_apart[1]
        )?;
        let kinds: Vec<String> = self
            .by_kind
            .iter()
            .map(|((k, own), n)| format!("{k}{}={n}", if *own { "/viewer" } else { "/other" }))
            .collect();
        writeln!(f, "kinds {}", kinds.join(" "))?;
        let cards: Vec<String> = self.by_card.iter().map(|(c, n)| format!("{}={n}", c.name())).collect();
        writeln!(f, "cards {}", cards.join(" "))?;
        let mut played: BTreeMap<CardId, [u64; 2]> = BTreeMap::new();
        for (&(c, own), &n) in &self.plays {
            played.entry(c).or_default()[usize::from(!own)] += n;
        }
        let plays: Vec<String> = played.iter().map(|(c, [v, o])| format!("{}={v}/{o}", c.name())).collect();
        write!(f, "plays_viewer/other {}", plays.join(" "))?;
        if !self.throned.is_empty() {
            let mut throned: BTreeMap<CardId, [u64; 2]> = BTreeMap::new();
            for (&(c, own), &n) in &self.throned {
                throned.entry(c).or_default()[usize::from(!own)] += n;
            }
            let throned: Vec<String> = throned.iter().map(|(c, [v, o])| format!("{}={v}/{o}", c.name())).collect();
            write!(f, "\nthroned_viewer/other {}", throned.join(" "))?;
        }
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

/// The other player's choice when both worlds offer the same choices. Playing every Treasure
/// at once would play hands that differ, so at the Action and Treasure decisions a card is
/// played one at a time and Stop comes one time in eight; elsewhere the agent chooses. Only a
/// choice of `legal` is returned.
fn other_choice(pick: Agent, d: Decision, legal: &Legal, rng: &mut Rng) -> Choice {
    match d.kind.asker {
        Asker::Turn(Phase::Treasure | Phase::Action) if d.kind.step == 0 => {
            let plays: Vec<Choice> =
                legal.as_slice().iter().copied().filter(|c| matches!(c, Choice::Card(_))).collect();
            let stop = legal.contains(Choice::Stop);
            if stop && (plays.is_empty() || rng.below(8) == 0) {
                Choice::Stop
            } else if plays.is_empty() {
                choose(pick, d, legal, rng)
            } else {
                plays[rng.below(plays.len() as u32) as usize]
            }
        }
        _ => choose(pick, d, legal, rng),
    }
}

/// What the viewer read in one step beside the zones: the answer, when it is a public one, and
/// what the step's moves showed. Two reads are the same when they hold the same answer and, for
/// each verb and player, show the same cards lying in the same place at the end of the step
/// (`places`), in any order but for whole hands (Crossroads twice): two plays of Bandit turning up the same four cards two by two in
/// either order leave the viewer knowing the same of the zones, and two hands drawn under
/// Possession do not when one of them is in the discard pile by then.
#[derive(Clone, Debug, Default)]
struct Read {
    answer: Option<Answer>,
    shown: Vec<Shown>,
}

/// The cards of each verb and player that lie in one place at the end of a step, and the number
/// moved. A whole hand shown is not added to another of the step: the number is how many of that
/// player's hands were shown up to it, 0 for every other act.
type Summary = BTreeMap<(&'static str, usize, Place, usize), (Counts, u16)>;

impl Read {
    fn summary(&self) -> Summary {
        let mut out = Summary::new();
        let mut hands = [0; Player::COUNT];
        for (e, place) in self.shown.iter().zip(places(&self.shown)) {
            if matches!(
                e.verb,
                TAKEN
                    | TAKEN_OPENLY
                    | TAKEN_TO_MAT
                    | CAME_BACK
                    | LEFT_PILE
                    | LEFT_HAND
                    | PUT_ON_DECK
                    | GROUP_SHOWN_OUT
                    | GROUP_GONE
                    | LEFT_GROUP
            ) {
                continue;
            }
            // Where a card turned up from the deck went, the act that took it there says.
            let place = if e.verb == REVEALED { Place::TurnedUp } else { place };
            let hand = if e.shows_a_whole_hand() {
                hands[e.player.index()] += 1;
                hands[e.player.index()]
            } else {
                0
            };
            let (c, moved) = out.entry((e.verb, e.player.index(), place, hand)).or_default();
            for (k, n) in e.cards.iter() {
                *c = c.with(k, c.get(k) + n);
            }
            // How large the shuffled pile was says how many cards reached it, which their own acts
            // show.
            *moved += if e.verb == SHUFFLE { 0 } else { e.moved };
        }
        out
    }
}

impl PartialEq for Read {
    fn eq(&self, other: &Read) -> bool {
        self.answer == other.answer && self.summary() == other.summary()
    }
}

/// What one step showed the viewer and hid again: the cards a public move took out of a hidden
/// place, read from the step and from the zones' counts before and after it, never from the
/// seen marks or the observation.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Shown {
    verb: &'static str,
    player: Player,
    cards: Counts,
    /// The number the act shows of cards it does not: cards discarded several at once, or
    /// looked at by the other player. The cards the discard pile held, for a shuffle. For a card that
    /// left a deck, whether the viewer had seen it there, 1 or 0.
    moved: u16,
    /// The deck position, counted from the bottom, of the one card an act showed in a deck
    /// (`LOOK`, `IN_PLACE`, `PUT_BACK`, `TOP_TO_DECK`, `SHOWN_TO_DECK`), or that a card left (`TAKEN`,
    /// `TAKEN_OPENLY`, `TAKEN_TO_MAT`). The number of the group for `LEFT_GROUP`.
    at: Option<u16>,
}

impl Shown {
    /// An act or a marker that shows no card.
    fn mark(verb: &'static str, player: Player) -> Shown {
        Shown { verb, player, cards: Counts::default(), moved: 0, at: None }
    }

    fn shows_a_whole_hand(&self) -> bool {
        matches!(self.verb, OPEN_HAND | "reveal the hand")
    }
}

/// Where the cards an act showed lie at the end of the step. An observation is a state and keeps
/// an act only there: by a mark on the card, or by the public zone it lies in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Place {
    /// Where a later act of the step does not follow it: a zone `visible` reads, or the deck
    /// under a card put there face up.
    Rest,
    /// The deck position, counted from the bottom.
    Deck(u16),
    Hand,
    InPlay,
    /// Turned up from the deck and still in the open group.
    TurnedUp,
    /// Among the cards that wait set aside face down.
    Waiting,
    Discard,
    /// The turn's play counts, for a play that moves no card.
    PlayCounts,
    /// No mark or zone keeps the act: its cards are in the shuffled part of a deck, the turn that
    /// counted the play is over, or a later act of the step showed the card again on its way
    /// elsewhere and is compared in its place.
    Nowhere,
}

/// Follows the cards of each act through the later acts of the step (`Place`). The one place
/// where the reading says how long an act can be known: `Read::summary` compares by it and
/// `forgotten` drops what is `Nowhere`.
fn places(shown: &[Shown]) -> Vec<Place> {
    followed(shown).into_iter().map(|(place, _)| place).collect()
}

/// `places`, each with the index of the act by which the cards came to the hand, or were shown
/// there, if one did.
fn followed(shown: &[Shown]) -> Vec<(Place, Option<usize>)> {
    let mut out: Vec<(Place, Option<usize>)> = Vec::with_capacity(shown.len());
    for (j, e) in shown.iter().enumerate() {
        for (x, (place, came)) in shown.iter().zip(&mut out) {
            if e.verb == TURN && *place == Place::PlayCounts {
                *place = Place::Nowhere;
            }
            if x.player != e.player {
                continue;
            }
            *place = match (e.verb, *place) {
                (CLEANUP, Place::Hand | Place::InPlay) => Place::Discard,
                (SHUFFLE, Place::Discard) => Place::Nowhere,
                (SHUFFLE, Place::Deck(ix)) => Place::Deck(ix + e.moved),
                (SHUFFLED_BACK, Place::Deck(_)) => Place::Nowhere,
                (DECK_DISCARDED, Place::Deck(_)) => Place::Discard,
                (GROUP_SHOWN_OUT, Place::TurnedUp) => Place::Nowhere,
                (GROUP_GONE, Place::TurnedUp) => Place::Discard,
                (TAKEN, Place::Deck(ix)) if e.at == Some(ix) => Place::Hand,
                (TAKEN_OPENLY, Place::Deck(ix)) if e.at == Some(ix) => Place::Nowhere,
                (TAKEN_TO_MAT, Place::Deck(ix)) if e.at == Some(ix) => Place::Rest,
                (TAKEN | TAKEN_OPENLY | TAKEN_TO_MAT, Place::Deck(ix)) if e.at.is_some_and(|at| at < ix) => {
                    Place::Deck(ix - 1)
                }
                // The same card shown again where it lies: the later act tells all that this one did.
                // Another card there means that something moved unseen, and both stay to be read.
                (IN_PLACE, Place::Deck(ix)) if x.verb == IN_PLACE && e.at == Some(ix) && e.cards == x.cards => {
                    Place::Nowhere
                }
                (CAME_BACK, Place::Waiting) if e.cards.iter().all(|(k, _)| x.cards.get(k) > 0) => Place::Hand,
                // One card of the kind on top was all the top proved, and it may be the one that
                // left.
                (LEFT_PILE, Place::Discard)
                    if x.verb == TOP && (e.moved > 0 || x.cards.iter().any(|(k, _)| e.cards.get(k) > 0)) =>
                {
                    Place::Nowhere
                }
                (_, place) => place,
            };
            if *place == Place::Hand {
                came.get_or_insert(j);
            }
        }
        let place = match e.verb {
            LOOK | IN_PLACE | PUT_BACK | TOP_TO_DECK | SHOWN_TO_DECK => e.at.map_or(Place::Rest, Place::Deck),
            IN_HAND | OPEN_HAND | DRAWN_POSSESSED | "reveal" | "reveal the hand" | "reveal into the hand" => {
                Place::Hand
            }
            PLAY | PLAY_AGAIN => Place::InPlay,
            REVEALED => Place::TurnedUp,
            LOOKED_WAITING => Place::Waiting,
            FACE_UP | IN_PILE | TOP | TOGETHER => Place::Discard,
            PLAY_SUPPLY | PLAY_ASIDE => Place::PlayCounts,
            _ => Place::Rest,
        };
        out.push((place, (place == Place::Hand).then_some(j)));
    }
    out
}

/// The cards of `at` that are in `after` and were not in `before`.
fn arrived(before: &State, after: &State, at: Loc) -> Counts {
    let mut c = Counts::default();
    for k in after.kinds.slots() {
        let (x, y) = (before.zones.count(at, k), after.zones.count(at, k));
        if y > x {
            c = c.with(k, y - x);
        }
    }
    c
}

fn one(c: Slot) -> Counts {
    Counts::default().with(c, 1)
}

/// The kinds the turn's plays (`Turn::played`) went up by between `before` and `after`: the
/// card a play that moves no card played, which no zone's counts show.
fn played_in_place(before: &State, after: &State) -> Counts {
    let mut c = Counts::default();
    for k in after.kinds.slots() {
        let (x, y) = (before.turn.played.get(k), after.turn.played.get(k));
        if y > x {
            c = c.with(k, y - x);
        }
    }
    c
}

/// Every card of `at`.
fn all(s: &State, at: Loc) -> Counts {
    s.kinds.slots().fold(Counts::default(), |c, k| c.with(k, s.zones.count(at, k)))
}

/// The kind of the card that step `st` took unshown from the discard pile of the viewer's opponent
/// onto the deck or into the hand, when it was the top: the viewer sees another kind on top, or no
/// pile, and so which card went.
fn top_gone(st: Step, before: &State, after: &State, viewer: Player) -> Option<Shown> {
    let (player, verb, at) = match st {
        Step::DiscardToDeck { player, .. } => (player, TOP_TO_DECK, Some(before.zones.size(Loc::Deck(player)))),
        Step::DiscardToHand { player, shown: false, .. } => (player, "reveal into the hand", None),
        _ => return None,
    };
    let top = |s: &State| s.zones.own[player.index()].discard_top;
    let gone = top(before).filter(|_| player != viewer && top(before) != top(after))?;
    Some(Shown { verb, player, cards: one(gone), moved: 0, at })
}

/// The card that step `st` took out of a discard pile, for `places`: its kind when the viewer
/// sees which (`top_gone`: as the pile's top), else the number.
fn left_the_pile(st: Step, before: &State, after: &State, viewer: Player, top_gone: bool) -> Option<Shown> {
    let put_back = matches!(st, Step::DiscardToDeck { .. });
    let unshown = put_back || matches!(st, Step::DiscardToHand { shown: false, .. });
    let player = [Player::P0, Player::P1].into_iter().find(|&p| {
        let [was, is] = [before, after].map(|s| s.zones.size(Loc::Discard(p)));
        is < was && (is > 0 || unshown)
    })?;
    let hidden = unshown && player != viewer && !top_gone;
    let gone = arrived(after, before, Loc::Discard(player));
    let (cards, moved) = if hidden { (Counts::default(), gone.total()) } else { (gone, 0) };
    (gone.total() > 0).then_some(Shown { verb: LEFT_PILE, player, cards, moved, at: None })
}

/// The cards that a step took out of a hand, when its act `e` shows each of them.
fn left_the_hand(e: Option<Shown>, before: &State, after: &State) -> Option<Shown> {
    let e = e?;
    let cards = arrived(after, before, Loc::Hand(e.player));
    let each_shown = cards.total() > 0 && cards.iter().all(|(k, n)| e.cards.get(k) >= n);
    each_shown.then_some(Shown { verb: LEFT_HAND, player: e.player, cards, moved: 0, at: None })
}

/// A card of an open group put back onto the deck when the group holds one kind and each card
/// before it was shown leaving: the group lies face up, so everybody knows which card is on top now.
/// Of several kinds put back, the order is the owner's to know, and `unshown` tells of the first.
/// Read from the cards that lay there, not from what the step says it shows.
fn put_back_openly(st: Step, before: &State, after: &State, unshown: &[bool; 2]) -> Option<Shown> {
    let Step::AsideToDeck { player, .. } = st else { return None };
    let (group, at) = (Loc::Aside(player), before.zones.size(Loc::Deck(player)));
    let open = all(before, group).iter().count() == 1 && !unshown[player.index()];
    let cards = arrived(after, before, group);
    (open && cards.total() == 1).then_some(Shown { verb: PUT_BACK, player, cards, moved: 0, at: Some(at) })
}

/// The groups of waiting cards that a step took cards from.
fn left_groups(before: &State, after: &State) -> Vec<Shown> {
    let mut groups: Vec<Group> = before.zones.waiting.as_slice().iter().map(|w| w.group).collect();
    groups.dedup();
    let left = groups.into_iter().map(|g| {
        let [was, is] = [before, after].map(|s| s.zones.size(Loc::Waiting(g)));
        let at = Some(g.number().into());
        Shown { moved: was.saturating_sub(is), at, ..Shown::mark(LEFT_GROUP, g.owner()) }
    });
    left.filter(|e| e.moved > 0).collect()
}

/// The marker for a player's open group that a step emptied: whether the acts that took its cards
/// out, `e` the last of them, showed each. `unshown` keeps that for a group emptied card by card.
fn group_emptied(e: Option<Shown>, before: &State, after: &State, unshown: &mut [bool; 2]) -> Option<Shown> {
    let player = [Player::P0, Player::P1]
        .into_iter()
        .find(|&p| after.zones.size(Loc::Aside(p)) < before.zones.size(Loc::Aside(p)))?;
    let gone = arrived(after, before, Loc::Aside(player));
    let shows = |e: &Shown| {
        e.player == player
            && matches!(e.verb, FACE_UP | "trash" | "reveal into the hand" | PUT_BACK)
            && gone.iter().all(|(k, n)| e.cards.get(k) >= n)
    };
    let unshown = &mut unshown[player.index()];
    *unshown |= !e.is_some_and(|e| shows(&e));
    if after.zones.size(Loc::Aside(player)) > 0 {
        return None;
    }
    let verb = if std::mem::take(unshown) { GROUP_GONE } else { GROUP_SHOWN_OUT };
    Some(Shown { verb, player, cards: Counts::default(), moved: 0, at: None })
}

/// The cards of either player that left the Tavern mat between `before` and `after`: called,
/// which puts them into play (`turn::call`).
fn called(before: &State, after: &State) -> Option<Shown> {
    [Player::P0, Player::P1].into_iter().find_map(|p| {
        let cards = arrived(after, before, Loc::Tavern(p));
        (cards.total() > 0).then_some(Shown { verb: PLAY, player: p, cards, moved: 0, at: None })
    })
}

/// The public event of step `st`, which turned `before` into `after`, for the verbs whose card
/// leaves or stays in a hidden place (`zones::Move::vis`). A step that shuffled and runs again
/// shows nothing in that pass. Plays, gains to the discard pile and moves into the trash also
/// change public zones, which `visible` reads; they are kept here too, because a later frame of
/// the same step can take the card out of those zones again (a card played, then discarded in
/// the Clean-up the step runs into), while the viewer's log keeps the act.
fn shown_by(st: Step, before: &State, after: &State) -> Option<Shown> {
    let in_hand = |p: Player, c: Slot| if before.zones.count(Loc::Hand(p), c) > 0 { one(c) } else { Counts::default() };
    let all = |at: Loc| all(before, at);
    let trashed = |p: Player| {
        let (t, q) = (arrived(before, after, Loc::Trash), arrived(before, after, Loc::PossessedTrash(p)));
        let mut c = t;
        for (k, n) in q.iter() {
            c = c.with(k, c.get(k) + n);
        }
        c
    };
    // In a possessed turn the possessor learns what the possessed player alone would: the cards
    // drawn, and the discard pile looked through (Dominion-Alchemy-Rules p.5).
    let possessed = |p: Player| {
        let t = &before.turn;
        t.kind == TurnKind::Possessed && t.player == p && t.controller != p
    };
    let (verb, player, cards) = match st {
        Step::Draw { player, .. } if possessed(player) => {
            (DRAWN_POSSESSED, player, arrived(before, after, Loc::Hand(player)))
        }
        Step::TopToVillage { player } if possessed(player) => {
            (DOWN_POSSESSED, player, arrived(before, after, Loc::VillageMat(player)))
        }
        Step::SetAsideDown { player, to, .. } if possessed(player) => {
            (DOWN_POSSESSED, player, arrived(before, after, to))
        }
        Step::TopToWaiting { player, group } if possessed(player) => {
            (DOWN_POSSESSED, player, arrived(before, after, Loc::Waiting(group)))
        }
        Step::SetAsideSelected { from: Loc::Hand(player), group } if possessed(player) => {
            (DOWN_POSSESSED, player, arrived(before, after, Loc::Waiting(group)))
        }
        Step::Return { group, .. } | Step::ReturnGroup { group } if possessed(group.owner()) => {
            let player = group.owner();
            (CAME_BACK, player, arrived(before, after, Loc::Hand(player)))
        }
        // Public, on a face-up mat.
        Step::ToMat { player, mat, .. } => ("put on the mat", player, arrived(before, after, mat)),
        Step::LookDiscard { player } if possessed(player) => {
            ("look at the discard pile", player, all(Loc::Discard(player)))
        }
        Step::Reveal { player, card } => ("reveal", player, in_hand(player, card)),
        Step::RevealHand { player } => ("reveal the hand", player, all(Loc::Hand(player))),
        Step::RevealTopdeck { player, card } => (SHOWN_TO_DECK, player, in_hand(player, card)),
        Step::RevealTop { player, .. } => (REVEALED, player, arrived(before, after, Loc::Aside(player))),
        Step::TopToHand { player }
        | Step::ShownToHand { player, .. }
        | Step::AsideToHand { player, .. }
        | Step::DiscardToHand { player, shown: true, .. } => {
            ("reveal into the hand", player, arrived(before, after, Loc::Hand(player)))
        }
        Step::RevealDiscard { player } => ("reveal the discard pile", player, all(Loc::Discard(player))),
        Step::DiscardToDeckShown { player, .. } => {
            let cards = arrived(after, before, Loc::Discard(player));
            let at = (cards.total() == 1).then_some(before.zones.size(Loc::Deck(player)));
            return (cards.total() > 0).then_some(Shown { verb: SHOWN_TO_DECK, player, cards, moved: 0, at });
        }
        Step::Gain { player, .. } => {
            let mut c = Counts::default();
            for k in before.kinds.slots() {
                let (x, y) = (before.zones.count(Loc::Supply, k), after.zones.count(Loc::Supply, k));
                if x > y {
                    c = c.with(k, x - y);
                }
            }
            ("gain", player, c)
        }
        Step::GainFromTrash { player, .. } => ("gain", player, arrived(after, before, Loc::Trash)),
        Step::TakeMoved { to: TakeTo::Trash } => {
            let (player, _) = crate::turn::takes(before)?;
            ("trash", player, trashed(player))
        }
        Step::TakeMoved { .. } => {
            let (player, card) = crate::turn::takes(before)?;
            let went = before.zones != after.zones;
            (MOVED_ON, player, if went { one(card) } else { Counts::default() })
        }
        Step::PlayMoved => {
            let (player, card) = crate::turn::takes(before)?;
            (PLAY, player, one(card))
        }
        Step::RevealMoved => {
            let (player, card) = crate::turn::takes(before)?;
            ("reveal", player, one(card))
        }
        Step::Trash { player, .. } | Step::TrashFromDeck { player, .. } => ("trash", player, trashed(player)),
        Step::MoveThis { me, to: Loc::Trash } => ("trash", me.owner(), trashed(me.owner())),
        Step::TrashTop { player, .. } | Step::TrashHand { player } => ("trash", player, trashed(player)),
        Step::TrashSelected { from } => {
            let player = from.owner()?;
            ("trash", player, trashed(player))
        }
        Step::DiscardSelected { from } => {
            let moved = before.zones.size(from).saturating_sub(after.zones.size(from));
            let player = from.owner()?;
            return (moved > 0).then_some(Shown { verb: TOGETHER, player, cards: Counts::default(), moved, at: None });
        }
        Step::DiscardTop { player, .. } => {
            let deck = Loc::Deck(player);
            let moved = before.zones.size(deck).saturating_sub(after.zones.size(deck));
            return (moved > 0).then_some(Shown { verb: TOGETHER, player, cards: Counts::default(), moved, at: None });
        }
        // Each card of the set is shown.
        Step::DiscardShown { from } => {
            let player = from.owner()?;
            (FACE_UP, player, *before.zones.selected(player))
        }
        // Public: which Boon left the deck.
        Step::TurnBoon => {
            let turned = after.fate.turned & !before.fate.turned;
            let boon = BOONS.iter().enumerate().find(|&(i, _)| turned >> i & 1 != 0)?.1;
            return Some(Shown {
                verb: boon.name(),
                player: before.turn.player,
                cards: Counts::default(),
                moved: 0,
                at: None,
            });
        }
        Step::Discard { player, .. }
        | Step::DiscardFromDeck { player, .. }
        | Step::DiscardFromTop { player, .. }
        | Step::DiscardAside { player, .. } => (FACE_UP, player, arrived(before, after, Loc::Discard(player))),
        Step::DeckToDiscard { player } => {
            let moved = before.zones.size(Loc::Deck(player));
            let cards = Counts::default();
            return (moved > 0).then_some(Shown { verb: DECK_DISCARDED, player, cards, moved, at: None });
        }
        // The open group is face up, so both players know the cards that go back.
        Step::ShuffleAsideIntoDeck { player } => {
            let cards = all(Loc::Aside(player));
            return Some(Shown { verb: SHUFFLED_BACK, player, cards, moved: cards.total(), at: None });
        }
        Step::SetAside { player, .. } => ("set aside", player, arrived(before, after, Loc::Aside(player))),
        Step::HandToTavern { player, .. } => ("to the mat", player, arrived(before, after, Loc::Tavern(player))),
        Step::Play { owner, card, from, .. } => {
            let from = if let Loc::DeckTop(p, _) = from { Loc::Deck(p) } else { from };
            let entered = before.zones.size(from) > after.zones.size(from);
            (PLAY, owner, if entered { one(card) } else { Counts::default() })
        }
        Step::Replay { target, .. } => (PLAY_AGAIN, target.owner(), played_in_place(before, after)),
        Step::PlaySupply { me, .. } => (PLAY_SUPPLY, me.owner(), played_in_place(before, after)),
        Step::PlayAside { me, card: _ } => (PLAY_ASIDE, me.owner(), played_in_place(before, after)),
        Step::Inherit { player, card: Some(k) } => {
            let set =
                after.inherited(player) == Heir::Bought(Some(k)) && before.inherited(player) != after.inherited(player);
            (INHERIT, player, if set { one(k) } else { Counts::default() })
        }
        // Public, whether or not anyone has to follow it: which Hex left the deck, which the discard
        // pile may just have become.
        Step::HexOthers(me) => {
            let deck = if before.fate.hexes == 0 { before.fate.hexes_discard } else { before.fate.hexes };
            let turned = deck & !after.fate.hexes;
            let hex = HEXES.iter().enumerate().find(|&(i, _)| turned >> i & 1 != 0)?.1;
            return Some(Shown { verb: hex.name(), player: me.owner(), cards: Counts::default(), moved: 0, at: None });
        }
        // Public, whichever Boon it is and whatever it does.
        Step::ReceiveBoon { player, held: Some(boon) } => {
            return Some(Shown { verb: boon.id().name(), player, cards: Counts::default(), moved: 0, at: None });
        }
        _ => return None,
    };
    (cards.total() > 0).then_some(Shown { verb, player, cards, moved: 0, at: None })
}

/// The cards whose instructions show everybody the top cards of a deck and leave them there, and
/// how many (Dominion-Nocturne-Rules p.9, Seaside2nd p.5, Dominion-Adventures-Rules p.13, Empires
/// rulebook p.8 as later changed, CornucopiaGuilds-2024 p.4, p.6, `docs/rules/cards/intrigue.md`; Hunter: `docs/rules/cards/allies.md`; Poet: `docs/rules/cards/rising_sun.md`). Written from the rules, not read
/// from the card files: a card that shows what it should only look at, or shows more, does so in the
/// steps and in the log alike, and this list is what tells it from a card that may.
const REVEALS_IN_PLACE: [(CardId, u8); 15] = [
    (id::PATRICIAN, 1),
    (id::WILL_O_WISP, 1),
    (id::SEA_CHART, 1),
    (id::MAGPIE, 1),
    (id::CHARIOT_RACE, 1),
    (id::VAGRANT, 1),
    (id::IRONMONGER, 1),
    (id::WANDERING_MINSTREL, 3),
    (id::WISHING_WELL, 1),
    (id::ADVISOR, 3),
    (id::CARNIVAL, 4),
    (id::HUNTING_PARTY, 1),
    (id::HUNTER, 3),
    (id::SEER, 3),
    (id::POET, 1),
];

/// The cards that discard several cards at once and show each of them: Quest, Shepherd, Opulent
/// Castle and Witch's Hut (`docs/rules/cards/`). Of any other such discard the other player sees the
/// number and the top card (Q-0009). Written from the rules, as `REVEALS_IN_PLACE` is.
const DISCARDS_FACE_UP: [CardId; 4] = [id::QUEST, id::SHEPHERD, id::OPULENT_CASTLE, id::WITCHS_HUT];

/// Whether the rules let the card `by` show what step `st` shows in `before`, for a step that
/// discards several cards face up (`DISCARDS_FACE_UP`) and the one that shows a whole discard pile:
/// Bad Omens, when it put fewer than two Coppers onto the deck it had emptied
/// (Dominion-Nocturne-Rules p.10).
fn may_show(st: Step, by: Option<CardId>, before: &State) -> bool {
    match st {
        Step::RevealDiscard { player } => by == Some(id::BAD_OMENS) && before.zones.size(Loc::Deck(player)) < 2,
        Step::DiscardShown { .. } => by.is_some_and(|c| DISCARDS_FACE_UP.contains(&c)),
        _ => true,
    }
}

/// The cards at the top of a deck that step `st` of the card `by` showed the viewer where they
/// lie, one entry a position: revealed to everybody, as far as the card may (`REVEALS_IN_PLACE`),
/// or looked at by their owner, which the viewer sees when it is the viewer's deck or turn
/// (Dominion2nd p.8, Dominion-Alchemy-Rules p.5). Of another player's look the viewer sees the
/// number.
fn shown_in_the_deck(st: Step, by: Option<CardId>, before: &State, after: &State, viewer: Player) -> Vec<Shown> {
    let (verb, player, n) = match st {
        Step::RevealInPlace { player, n } => {
            let may = REVEALS_IN_PLACE.iter().find(|&&(card, _)| Some(card) == by).map_or(0, |&(_, n)| n);
            (IN_PLACE, player, n.min(may))
        }
        Step::Look { player, n } => (LOOK, player, n),
        _ => return Vec::new(),
    };
    // The pass that shuffled first shows nothing.
    if after.zones.size(Loc::Discard(player)) != before.zones.size(Loc::Discard(player)) {
        return Vec::new();
    }
    let deck = &after.zones.own[player.index()].deck;
    let top = deck.len.saturating_sub(n.into())..deck.len;
    let t = &before.turn;
    let decides = t.kind == TurnKind::Possessed && t.player == player && t.controller == viewer;
    if verb == LOOK && player != viewer && !decides {
        return vec![Shown { verb, player, cards: Counts::default(), moved: top.len() as u16, at: None }];
    }
    top.filter_map(|ix| {
        let (k, _) = deck.cells[ix as usize].card()?;
        Some(Shown { verb, player, cards: one(k), moved: 0, at: Some(ix) })
    })
    .collect()
}

/// The positions whose cards left a deck between `before` and `after`, the highest first. A card
/// can leave from under others (picked among those looked at), so the length alone does not say
/// which. Of equal cells next to each other the highest counts as gone. Empty when what is left
/// is not the old deck without some cards.
fn left_the_deck(before: &Deck, after: &Deck) -> Vec<u16> {
    let (was, now) = (&before.cells[..before.len as usize], &after.cells[..after.len as usize]);
    if now.len() >= was.len() {
        return Vec::new();
    }
    let mut kept = 0;
    let mut gone = Vec::new();
    for (ix, cell) in was.iter().enumerate() {
        if now.get(kept) == Some(cell) {
            kept += 1;
        } else {
            gone.push(ix as u16);
        }
    }
    gone.reverse();
    if kept == now.len() {
        gone
    } else {
        Vec::new()
    }
}

/// The player whose looked-at cards step `st` takes from, and how many lie there.
fn looked_at(st: Step) -> Option<(Player, u8)> {
    match st {
        Step::Trash { from: Loc::DeckTop(p, n), .. }
        | Step::Discard { from: Loc::DeckTop(p, n), .. }
        | Step::TrashSelected { from: Loc::DeckTop(p, n) }
        | Step::DiscardSelected { from: Loc::DeckTop(p, n) } => Some((p, n)),
        _ => None,
    }
}

/// The cards that left the top `n` cards of a deck while their owner looked at them. They lie in the
/// owner's hand then (Dominion2nd p.8), so no place of theirs is public: each counts as gone from the
/// lowest of the `n`. One that left alone is known to have been one the viewer had seen when the
/// viewer had seen one of its kind there; of several, the viewer sees no more than one.
fn left_the_looked_at(before: &Deck, after: &Deck, n: u8, viewer: Player) -> Vec<(u16, Option<(Slot, Seen)>)> {
    let base = before.len.saturating_sub(n.into());
    let gone = before.len.saturating_sub(after.len);
    let window = |d: &Deck| d.cells[base as usize..d.len as usize].iter().filter_map(|c| c.card()).collect::<Vec<_>>();
    let (was, now) = (window(before), window(after));
    let count = |cards: &[(Slot, Seen)], k: Slot| cards.iter().filter(|c| c.0 == k).count();
    let card = was.iter().map(|c| c.0).find(|&k| count(&was, k) > count(&now, k)).filter(|_| gone == 1);
    let known = |k| was.iter().any(|&(x, seen)| x == k && seen.by(viewer));
    let card = card.map(|k| (k, if known(k) { Seen::only(viewer) } else { Seen::NOBODY }));
    vec![(base, card); gone as usize]
}

/// `State::step`, run one frame at a time as the engine's run loop runs them, so that each step
/// frame can be read as it runs (`shown_by`). `world_step` checks that the state it ends in is
/// the one `State::step` reaches.
fn step_seen(s: &mut State, c: Choice, chance: &mut dyn Chance, viewer: Player) -> Result<Vec<Shown>, Illegal> {
    if s.result.is_some() {
        return Err(Illegal::GameOver);
    }
    let mut steps = Steps::new();
    // The card whose instructions run: the one that asked, then each whose play goes on and each
    // Hex received.
    let mut by = s.decision().and_then(|d| match d.kind.asker {
        Asker::Card(card) => Some(card),
        Asker::Turn(_) => None,
    });
    let top = s.stack.pop().expect("a game in progress is paused at a decision");
    match top.answer(s, &mut steps, c) {
        Err(e) => {
            s.stack.push(top);
            return Err(e);
        }
        Ok(Answered::Stays) => s.stack.push(top),
        Ok(Answered::Done) => {}
    }
    steps.flush(s);
    let mut shown = Vec::new();
    let mut again: Vec<(usize, Shown)> = Vec::new();
    // Whether each player's open group lost a card in this step that no act showed leaving.
    let mut unshown = [false; Player::COUNT];
    loop {
        if s.result.is_some() {
            return Ok(shown);
        }
        let Some(top) = s.stack.pop() else {
            s.stack.push(Frame::Engine(EngineFrame::StartTurn));
            continue;
        };
        let piles = [Player::P0, Player::P1]
            .map(|p| (s.zones.size(Loc::Deck(p)), s.zones.size(Loc::Discard(p)), s.zones.own[p.index()].discard_top));
        let (mut face_up, mut open) = (None, None);
        let to_mat = matches!(top, Frame::Engine(EngineFrame::Step(Step::TopToVillage { .. })));
        let put_back = matches!(top, Frame::Engine(EngineFrame::Step(Step::DiscardToDeck { .. })));
        let mut gone: [Vec<(u16, Option<(Slot, Seen)>)>; Player::COUNT] = [Vec::new(), Vec::new()];
        if top.asking(s).is_none() {
            match top {
                Frame::Engine(EngineFrame::Step(st)) => {
                    if let Step::ReceiveHex { hex: Some(hex), .. } = st {
                        by = Some(hex.id());
                    }
                    // The rest of an Omen runs after the card the last Sun brings, with its questions and
                    // its Hexes: the reveal is then the Omen's, whose own frame waits under it for the card.
                    let of_omen = s.stack.last().and_then(|f| f.card()).filter(|&c| info(c).types.has(Types::OMEN));
                    let by = if matches!(st, Step::RevealInPlace { .. }) { of_omen.or(by) } else { by };
                    let before = *s;
                    top.proceed(s, &mut steps, chance);
                    let e = shown_by(st, &before, s).filter(|_| may_show(st, by, &before));
                    let e = e.or_else(|| put_back_openly(st, &before, s, &unshown));
                    face_up = e.filter(|e| e.verb == FACE_UP);
                    open = e.filter(|e| matches!(e.verb, REVEALED | FACE_UP | "trash" | "reveal into the hand"));
                    gone = [0, 1].map(|p| {
                        let (was, now) = (&before.zones.own[p].deck, &s.zones.own[p].deck);
                        if let Some((_, n)) = looked_at(st).filter(|(q, _)| q.index() == p) {
                            return left_the_looked_at(was, now, n, viewer);
                        }
                        let at = left_the_deck(was, now);
                        at.into_iter().map(|ix| (ix, was.cells[ix as usize].card())).collect()
                    });
                    if let Step::PlaceKnown { player, .. } = st {
                        let cells = |s: &State| s.zones.own[player.index()].deck.cells;
                        let at = cells(&before).iter().zip(cells(s)).position(|(x, y)| *x != y);
                        let at = at.map(|ix| ix as u16);
                        shown.extend(at.map(|at| Shown { at: Some(at), ..Shown::mark(PUT_ON_DECK, player) }));
                    }
                    shown.extend(e);
                    shown.extend(shown_in_the_deck(st, by, &before, s, viewer));
                    shown.extend(group_emptied(e, &before, s, &mut unshown));
                    let top = top_gone(st, &before, s, viewer);
                    shown.extend(top);
                    shown.extend(left_the_pile(st, &before, s, viewer, top.is_some()));
                    shown.extend(left_the_hand(e, &before, s));
                    shown.extend(left_groups(&before, s));
                }
                // Throne Room's later plays of its card, which is in play.
                Frame::Engine(EngineFrame::NextPlay { me, .. }) => {
                    let before = *s;
                    top.proceed(s, &mut steps, chance);
                    let cards = played_in_place(&before, s);
                    if cards.total() > 0 {
                        shown.push(Shown { verb: PLAY_AGAIN, player: me.owner(), cards, moved: 0, at: None });
                    }
                }
                // A Reckless card's instructions start over. The entry lasts while the second time
                // is under way: the stack is higher than it was under this frame.
                Frame::Engine(EngineFrame::Playing { me, follow, .. }) => {
                    by = Some(s.kinds.id_of(me.card));
                    if follow < crate::turn::follow(s, me.card) {
                        let e =
                            Shown { verb: FOLLOW_AGAIN, player: me.owner(), cards: one(me.card), moved: 0, at: None };
                        again.push((s.stack.as_slice().len(), e));
                    }
                    top.proceed(s, &mut steps, chance);
                }
                // An Event bought: public, and the observation keeps it (`Observation::inherited`).
                Frame::Engine(EngineFrame::Event { player, .. }) => {
                    top.proceed(s, &mut steps, chance);
                    shown.push(Shown { verb: BOUGHT, player, cards: Counts::default(), moved: 0, at: None });
                }
                // A Reserve card called from the Tavern mat.
                Frame::Engine(EngineFrame::Fire(_)) => {
                    let before = *s;
                    top.proceed(s, &mut steps, chance);
                    shown.extend(called(&before, s));
                }
                // A turn starts: `start_turn` makes the turn's play counts anew, whoever's turn
                // and of whatever kind.
                Frame::Engine(EngineFrame::StartTurn) => {
                    top.proceed(s, &mut steps, chance);
                    let player = s.turn.player;
                    shown.push(Shown { verb: TURN, player, cards: Counts::default(), moved: 0, at: None });
                    // The possessor sees the hand and the cards that lie face down
                    // (Dominion-Alchemy-Rules p.5, Q-0062), also when the turn offers nothing and
                    // passes within the step.
                    if s.turn.kind == TurnKind::Possessed && player != viewer {
                        let hand = all(s, Loc::Hand(player));
                        shown.push(Shown { verb: OPEN_HAND, player, cards: hand, moved: 0, at: None });
                        shown.extend(looked_face_down(s, player));
                    }
                }
                Frame::Engine(EngineFrame::CleanupDiscard) => {
                    let player = s.turn.player;
                    let before = *s;
                    top.proceed(s, &mut steps, chance);
                    let cards = arrived(&before, s, Loc::Supply);
                    let in_order: Vec<Slot> = (before.zones.columns().zip(s.zones.columns()))
                        .flat_map(|(was, now)| now[was.len()..].to_vec())
                        .collect();
                    if in_order.is_empty() && cards.total() > 0 {
                        shown.push(Shown { verb: RETURN, player, cards, moved: 0, at: None });
                    }
                    shown.extend(in_order.into_iter().map(|k| {
                        let cards = Counts::default().with(k, 1);
                        Shown { verb: RETURN, player, cards, moved: 0, at: None }
                    }));
                    shown.push(Shown { verb: CLEANUP, player, cards: Counts::default(), moved: 0, at: None });
                }
                _ => top.proceed(s, &mut steps, chance),
            }
        } else {
            let mut legal = Legal::EMPTY;
            top.legal(s, &mut legal);
            match legal.as_slice() {
                [] if top.is_pick() => {
                    let _ = top.answer(s, &mut steps, Choice::Stop);
                }
                [] => {}
                &[only] if s.rules.auto_single && !s.turn.return_first => {
                    let answered = top.answer(s, &mut steps, only).expect("the only legal choice is accepted");
                    if answered == Answered::Stays {
                        s.stack.push(top);
                    }
                }
                _ => {
                    s.stack.push(top);
                    s.turn.returned = true;
                    s.turn.return_first = false;
                    shown.extend(again.into_iter().map(|(_, e)| e));
                    return Ok(shown);
                }
            }
        }
        for (p, (deck, discard, top)) in [Player::P0, Player::P1].into_iter().zip(piles) {
            let (now, size) = (s.zones.own[p.index()].discard_top, s.zones.size(Loc::Discard(p)));
            let discarded_face_up = |t: Slot| face_up.is_some_and(|e: Shown| e.player == p && e.cards.get(t) > 0);
            if let Some(t) = now.filter(|&t| (Some(t) != top || size != discard) && !discarded_face_up(t)) {
                shown.push(Shown { verb: TOP, player: p, cards: one(t), moved: 0, at: None });
            }
            let left = s.zones.size(Loc::Deck(p));
            if discard > 0 && size == 0 && left > deck && !put_back {
                shown.push(Shown { verb: SHUFFLE, player: p, cards: Counts::default(), moved: discard, at: None });
            }
            let openly = open.is_some_and(|e: Shown| e.player == p && e.cards.total() == deck.saturating_sub(left));
            let verb = if openly { TAKEN_OPENLY } else { TAKEN };
            let verb = if to_mat { TAKEN_TO_MAT } else { verb };
            if left > deck && size >= discard {
                let at = Some(deck);
                shown.push(Shown { verb: PUT_ON_DECK, player: p, cards: Counts::default(), moved: 0, at });
            }
            for (n, ix) in (left..deck).rev().enumerate() {
                let (at, card) = gone[p.index()].get(n).copied().unwrap_or((ix, None));
                let marked = card.filter(|(_, seen)| seen.by(viewer));
                let alone = open.filter(|e: &Shown| openly && e.cards.total() == 1).map(|e| e.cards);
                let cards = marked.map(|(k, _)| one(k)).or(alone).unwrap_or_default();
                shown.push(Shown { verb, player: p, cards, moved: marked.is_some().into(), at: Some(at) });
            }
        }
        steps.flush(s);
        again.retain(|&(under, _)| s.stack.as_slice().len() > under);
    }
}

/// A Reckless card's instructions followed for the second time in one play, and not to their end
/// when the step paused. Public, as Throne Room's second play is: everybody sees the player
/// carry the instructions out and start them over, and the observation keeps it (the frame
/// stack, where the play waits for its second time or no longer does).
const FOLLOW_AGAIN: &str = "follow the instructions again";

/// A card put into play from where it lay (`view::Play::Entered`), or called from the Tavern
/// mat.
const PLAY: &str = "play";

/// A card in play played again (`view::Play::Again`): Throne Room's later plays, Royal
/// Carriage's replay.
const PLAY_AGAIN: &str = "play again";
/// The card just gained or discarded, moved on in sight of both.
const MOVED_ON: &str = "take the moved card";

/// A Supply card played and left there (`view::Play::Supply`): Band of Misfits, Overlord.
const PLAY_SUPPLY: &str = "play from the Supply";

/// A set-aside card played and left set aside (`view::Play::Aside`): Way of the Mouse's card,
/// or the card under the Estate token of an Estate's player (Inheritance).
const PLAY_ASIDE: &str = "play aside";

/// Cards the possessed player drew in a possessed turn, which the possessor sees, the next hand
/// drawn in its Clean-up included.
const DRAWN_POSSESSED: &str = "drawn under possession";

/// The hand of the possessed player when its possessed turn starts, which the possessor sees.
const OPEN_HAND: &str = "hand open under possession";

/// All the cards of a hand that a step showed (`in_one_hand`).
const IN_HAND: &str = "shown and in the hand";

/// A deck position a player looked at.
const LOOK: &str = "look at the deck";

/// A deck position shown to everybody.
const IN_PLACE: &str = "reveal in place";

/// A whole deck put into the discard pile, unseen but for the top.
const DECK_DISCARDED: &str = "discard the deck";

/// The marker `step_seen` puts where a card left a deck, with the position it left, for the hand.
const TAKEN: &str = "taken from the deck";

/// `TAKEN`, by an act that shows the card itself: turned up, discarded face up, trashed, or shown
/// on its way to the hand.
const TAKEN_OPENLY: &str = "taken from the deck face up";

/// The marker `step_seen` puts where a card went onto a deck or cards of a deck changed places: the
/// lowest position it touched.
const PUT_ON_DECK: &str = "put onto the deck";

/// A card of the open group put back onto the deck when no order is to hide (`put_back_openly`),
/// with its position.
const PUT_BACK: &str = "put back from the open group";

/// The marker `step_seen` puts where a player's open group ends, each of its cards shown again by
/// the act that took it out.
const GROUP_SHOWN_OUT: &str = "the open group shown out";

/// Where it ends otherwise: Famine shuffles cards of it back, or several kinds go back onto the
/// deck.
const GROUP_GONE: &str = "the open group gone";

/// The marker `step_seen` puts where a card left a discard pile, but for a shuffle.
const LEFT_PILE: &str = "taken from the discard pile";

/// The top of a discard pile put onto the deck by a move that shows its card to its owner only.
const TOP_TO_DECK: &str = "the top of the discard pile put onto the deck";

/// A card shown on its way onto the deck, from the hand or, with its position, from the discard pile.
const SHOWN_TO_DECK: &str = "reveal onto the deck";

/// The marker `step_seen` puts where cards left a hand by an act that shows them: played,
/// discarded face up, trashed, set aside, or put onto the deck openly.
const LEFT_HAND: &str = "taken from the hand face up";

/// Cards the possessed player put face down in a possessed turn: on the Native Village mat, or set
/// aside by Haven.
const DOWN_POSSESSED: &str = "put face down under possession";

/// The cards of a player that lie face down from earlier turns and stay there: the Native Village
/// mat, and those set aside that nothing brings back. The possessor sees them when the possessed
/// turn starts (Dominion-Alchemy-Rules p.5, Q-0062).
const LOOKED: &str = "look at the face-down cards";

/// Those that wait for an effect to bring them back, seen at the same time.
const LOOKED_WAITING: &str = "look at the cards that wait set aside";

/// The marker `step_seen` puts where the possessor saw such cards come back to the hand.
const CAME_BACK: &str = "back from the cards set aside";

/// The marker `step_seen` puts where cards left a group that waits set aside: how many, and the group's
/// number.
const LEFT_GROUP: &str = "taken from the cards set aside";

/// What the possessor of a turn of `p` sees of `p`'s face-down cards when the turn starts.
fn looked_face_down(s: &State, p: Player) -> impl Iterator<Item = Shown> {
    let stay = all(s, Loc::Stranded(p)).iter().fold(all(s, Loc::VillageMat(p)), |c, (k, n)| c.with(k, c.get(k) + n));
    let waiting = s.zones.waiting.as_slice().iter().filter(|w| w.group.owner() == p);
    let waiting = waiting.filter_map(|w| w.card.card()).fold(Counts::default(), |c, (k, _)| c.with(k, c.get(k) + 1));
    [(LOOKED, stay), (LOOKED_WAITING, waiting)].into_iter().filter(|(_, cards)| cards.total() > 0).flat_map(
        move |(verb, cards)| {
            let each: Vec<Counts> = match verb {
                LOOKED_WAITING => cards.iter().map(|(k, n)| Counts::default().with(k, n)).collect(),
                _ => vec![cards],
            };
            each.into_iter().map(move |cards| Shown { verb, player: p, cards, moved: 0, at: None })
        },
    )
}

/// The marker `step_seen` puts where a card left a deck for a mat, face down, with the position it
/// left: a mark on it goes with it, and stays there.
const TAKEN_TO_MAT: &str = "taken from the deck to a mat";

/// An Event bought (`view::Entry::Bought`).
const BOUGHT: &str = "buy an Event";

/// A Supply card set aside under a player's Estate token (`view::Verb::Inherit`).
const INHERIT: &str = "set aside under the Estate token";

/// The marker `step_seen` puts where a player's Clean-up discarded the hand and the cards in
/// play that do not stay.
const CLEANUP: &str = "clean-up";

/// Cards a player's Clean-up returned from play to their Supply pile
/// (`view::Verb::ReturnFromPlay`), read from the pile's count: of a pile of several kinds one card
/// at a time, in the order they lie.
const RETURN: &str = "return from play";

/// The marker `step_seen` puts where a turn started, with the new turn's player: the turn's
/// play counts (`Turn::played`) start empty there.
const TURN: &str = "turn start";

/// The marker `step_seen` puts where a player's discard pile went into the deck.
const SHUFFLE: &str = "shuffle";

/// Cards revealed from the deck that Famine shuffled back into it, straight from the open group.
const SHUFFLED_BACK: &str = "shuffle back into the deck";

/// The cards a player turned up from the deck (`Step::RevealTop`).
const REVEALED: &str = "reveal from the deck";

/// A card discarded in sight of both.
const FACE_UP: &str = "discard face up";

/// All the cards of a discard pile that a step showed there (`in_one_pile`).
const IN_PILE: &str = "shown and in the discard pile";

/// Several cards discarded at once: the number shows, and one card on top (`TOP`).
const TOGETHER: &str = "discard together";

/// The card shown on top of a discard pile after a frame changed the pile. A shuffle in the
/// same step can take it away before `visible` reads the pile. Not read when the frame
/// discarded that card face up: the top then shows no card the frame did not show, and which
/// of the cards lies on top after two such discards in one step depends on how the step split
/// the cards between them (Throne Room on Bandit), which the zones do not keep.
const TOP: &str = "top of the discard pile";

/// `read`, of a step that ended in `s`, without all that its observation need not show: what does
/// not last (`lasting`), and a top of the discard pile that the marks hold already (`held`). The
/// marks prove a lower bound of what a player knows (`zones.rs`), so an act is compared only by
/// what the place its cards reached can carry; everything else that the reads differ in must
/// differ in the observations.
fn forgotten(read: &Read, s: &State, viewer: Player) -> Read {
    in_one_hand(&but_the_held(&lasting(&forgotten_by_famine(read)), s, viewer))
}

/// `read` without which cards Famine shuffled back into the deck. The viewer saw them turned up,
/// and the observation keeps no "somewhere in the deck" for them, as for the cards that reach the
/// deck by way of the discard pile. Only those cards go, out of that player's latest reveal before
/// the shuffle: how many were revealed, how many went back, and the cards that did not (the
/// Actions, which are discarded) stay.
fn forgotten_by_famine(read: &Read) -> Read {
    let mut shown = read.shown.clone();
    for j in 0..shown.len() {
        let back = shown[j];
        if back.verb != SHUFFLED_BACK {
            continue;
        }
        let Some(reveal) = shown[..j].iter_mut().rfind(|e| e.verb == REVEALED && e.player == back.player) else {
            continue;
        };
        reveal.moved = reveal.cards.total();
        for (k, n) in back.cards.iter() {
            reveal.cards = reveal.cards.with(k, reveal.cards.get(k).saturating_sub(n));
        }
        shown[j].cards = Counts::default();
    }
    Read { answer: read.answer, shown }
}

/// Both reads without their answer when `lasting` drops the answer of either: the worlds took the
/// same decision, and one world's shuffle would leave that answer in the other read alone.
fn answers_forgotten_together(reads: [&Read; 2]) -> [Read; 2] {
    let forgotten = reads.iter().any(|r| r.answer.is_some() && lasting(r).answer.is_none());
    reads.map(|r| Read { answer: r.answer.filter(|a| !(forgotten && a.plays_of.is_some())), ..r.clone() })
}

/// `read` with the cards that each player discarded face up, and those seen on top after a discard
/// of cards at once, one or more, taken together as the cards of that pile. The pile keeps which
/// cards are known to lie in it and not how each came there: a victim of Sir Michael discards from
/// the hand, one card of it on top, and then two shown from the deck, and the card on top can have
/// changed places with one of those. Only when all of them still lie in the pile and its marks hold
/// every one, counted; else the acts of that player stay as they are.
fn in_one_pile(read: &Read, s: &State, viewer: Player) -> Read {
    let places = places(&read.shown);
    let mut rest: Vec<Option<Shown>> = read.shown.iter().copied().map(Some).collect();
    for p in [Player::P0, Player::P1] {
        let of_together = |j: usize| {
            let before = j.checked_sub(1).map(|i| read.shown[i]);
            before.is_some_and(|e| e.verb == TOGETHER && e.player == p)
        };
        let its = |j: usize| match read.shown[j] {
            Shown { verb: FACE_UP, player, .. } => player == p,
            Shown { verb: TOP, player, .. } => player == p && of_together(j),
            _ => false,
        };
        let its: Vec<usize> = (0..read.shown.len()).filter(|&j| its(j)).collect();
        let cards = its.iter().flat_map(|&j| read.shown[j].cards.iter());
        let cards = cards.fold(Counts::default(), |all, (k, n)| all.with(k, all.get(k) + n));
        let left = read.shown.iter().any(|e| e.verb == LEFT_PILE && e.player == p);
        let lie = !left && its.iter().all(|&j| places[j] == Place::Discard);
        let o = &s.zones.own[p.index()];
        let marks = if p == viewer { &o.discard } else { &o.discard_seen };
        if !its.is_empty() && lie && cards.iter().all(|(k, n)| marks.get(k) >= n) {
            its.iter().for_each(|&j| rest[j] = None);
            rest.push(Some(Shown { cards, ..Shown::mark(IN_PILE, p) }));
        }
    }
    Read { answer: read.answer, shown: rest.into_iter().flatten().collect() }
}

/// The reads of two worlds as they are, or with what lies in each discard pile taken together
/// (`in_one_pile`): the first way in which they differ in nothing but what is `forgotten`.
fn alike(worlds: [&State; 2], viewer: Player, reads: [&Read; 2]) -> Option<[Read; 2]> {
    let [a, b] = worlds;
    let as_they_are = reads.map(Clone::clone);
    let in_one_pile = [in_one_pile(reads[0], a, viewer), in_one_pile(reads[1], b, viewer)];
    let same = |[x, y]: &[Read; 2]| forgotten(x, a, viewer) == forgotten(y, b, viewer);
    [as_they_are, in_one_pile].into_iter().find(same)
}

/// `read` without the acts whose cards lie `Nowhere`: no mark can hold them, so they neither have
/// to show in the observation nor explain one that shows them.
fn lasting(read: &Read) -> Read {
    // The answer of a phase that plays cards, when a shuffle of the same player's discard pile
    // follows it in the step. What the answer showed is a card played face up, or none (Stop),
    // and the observation is a state, not a history: the card's play shows only in where the
    // card is now. It is in a public zone (in play, the trash, the Supply, a set-aside place),
    // where `visible` reads it apart; or in the discard pile after the shuffle, where its mark
    // keeps it; or it went to the discard pile before the shuffle and is in the deck with it, as
    // a shown card is. Any other answer, or one with no such shuffle, is kept.
    let answer = read
        .answer
        .filter(|a| a.plays_of.is_none_or(|p| !read.shown.iter().any(|e| e.verb == SHUFFLE && e.player == p)));
    let shown = read.shown.iter().zip(places(&read.shown)).filter(|x| x.1 != Place::Nowhere).map(|(e, _)| *e).collect();
    Read { answer, shown }
}

/// `read` with the cards shown that lie in a player's hand taken together, whichever act showed
/// each: the hand keeps the card and its mark, not whether it was drawn under Possession or
/// turned up into the hand (Will-o'-Wisp). A whole hand shown tells the hand anew, so it replaces
/// what the acts before it said of that hand (Royal Blacksmith twice); the cards that arrive after
/// it count one by one. An act that shows cards where they lie may show the same ones again, so of
/// those the most of a kind counts. A card that everybody saw leave the hand is no longer in it:
/// the act that took it shows it where it went (`LEFT_HAND`), and is compared there.
fn in_one_hand(read: &Read) -> Read {
    let mut shown = Vec::new();
    let mut hands: [BTreeMap<&str, Counts>; Player::COUNT] = Default::default();
    let taken_together = |acts: &mut BTreeMap<&str, Counts>, player| {
        let acts = std::mem::take(acts);
        let mut cards = Counts::default();
        for (k, n) in acts.values().flat_map(|c| c.iter()) {
            cards = cards.with(k, n.max(cards.get(k)));
        }
        let moved = 0;
        (!acts.is_empty()).then_some(Shown { verb: IN_HAND, player, cards, moved, at: None })
    };
    let followed = followed(&read.shown);
    for (j, e) in read.shown.iter().enumerate() {
        for (x, _) in read.shown.iter().zip(&followed).filter(|(_, (_, came))| *came == Some(j)) {
            let acts = &mut hands[x.player.index()];
            let whole = x.shows_a_whole_hand();
            if whole {
                acts.clear();
            }
            let arrives = matches!(x.verb, DRAWN_POSSESSED | LOOKED_WAITING | "reveal into the hand");
            let all = acts.entry(if whole || arrives { IN_HAND } else { x.verb }).or_default();
            *all = x.cards.iter().fold(*all, |all, (k, n)| all.with(k, all.get(k) + n));
        }
        let acts = &mut hands[e.player.index()];
        match e.verb {
            LEFT_HAND => {
                for all in acts.values_mut() {
                    *all = e.cards.iter().fold(*all, |all, (k, n)| all.with(k, all.get(k).saturating_sub(n)));
                }
            }
            CLEANUP => shown.extend(taken_together(acts, e.player).into_iter().chain([*e])),
            _ if followed[j].1.is_none() => shown.push(*e),
            _ => {}
        }
    }
    for (player, acts) in [Player::P0, Player::P1].into_iter().zip(&mut hands) {
        shown.extend(taken_together(acts, player));
    }
    Read { answer: read.answer, shown }
}

/// `read` without each top and shuffle that is `held`.
fn but_the_held(read: &Read, s: &State, viewer: Player) -> Read {
    let places = places(&read.shown);
    let shown = read.shown.iter().zip(places).filter(|&(e, place)| !held(e, place, s, viewer)).map(|(e, _)| *e);
    Read { answer: read.answer, shown: shown.collect() }
}

/// Whether the observation of `s` holds all that the top `e` of a discard pile showed. A top
/// proves that one card of its kind is in the pile, whether or not one was known to be there, so
/// once another card covers it the pile's marks hold it when they hold one of the kind. A pile
/// whose marks missed it is not excused. A card seen to arrive proves one more, which this does
/// not weigh. A shuffle shows no card: what it did is in the sizes of the deck and the pile, which
/// `visible` reads, and in the marks it ended.
fn held(e: &Shown, place: Place, s: &State, viewer: Player) -> bool {
    let o = &s.zones.own[e.player.index()];
    let known = if e.player == viewer { &o.discard } else { &o.discard_seen };
    let top_known = || e.cards.iter().all(|(k, _)| known.get(k) > 0);
    e.verb == SHUFFLE || e.verb == TOP && place == Place::Discard && top_known()
}

/// How a pair ends without a failure at the first step where the viewer reads its two worlds
/// apart.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Apart {
    /// The observations differ.
    Observed,
    /// The observations agree, and the reads differ only in what a shuffle in the step took into
    /// the deck (`forgotten`). `famine`: they differ in cards Famine shuffled back, and would
    /// not agree without `forgotten_by_famine`.
    Forgotten { famine: bool },
}

/// Whether the two worlds mark for the viewer different cards at one position of a deck that the
/// step left in its place, and no act of either showed one there. The worlds looked the same to
/// the viewer before the step, so such a mark came from nothing it saw, whatever else tells the
/// worlds apart. A deck that a shuffle of the step changed is not compared. The other
/// player's cards that wait set aside are compared the same way: only a turn the viewer controls
/// shows it one. A card that leaves them unseen may be any of them, so a mark of each kind goes with it:
/// a group that lost more cards in one world may have lost that many more marks of a kind there.
fn marked_unshown(worlds: [&State; 2], viewer: Player, reads: [&Read; 2]) -> bool {
    [Player::P0, Player::P1].into_iter().any(|p| {
        let acts = || reads.iter().flat_map(|r| &r.shown).filter(|e| e.player == p);
        let [x, y] = worlds.map(|s| {
            let of = s.zones.waiting.as_slice().iter().filter(|w| w.group.owner() == p);
            of.filter_map(|w| w.card.card().filter(|(_, seen)| seen.by(viewer)).map(|(k, _)| (w.group, k))).collect()
        }) as [Vec<(Group, Slot)>; 2];
        let unlike = x.iter().chain(&y).any(|mark| {
            let [in_x, in_y] = [&x, &y].map(|marks| marks.iter().filter(|m| *m == mark).count() as u16);
            let at = Some(mark.0.number().into());
            let of = |e: &&Shown| e.verb == LEFT_GROUP && e.player == p && e.at == at;
            let [left_x, left_y] = reads.map(|r| r.shown.iter().filter(of).map(|e| e.moved).sum::<u16>());
            in_x > in_y + left_y.saturating_sub(left_x) || in_y > in_x + left_x.saturating_sub(left_y)
        });
        if p != viewer && unlike && !acts().any(|e| matches!(e.verb, LOOKED_WAITING | DOWN_POSSESSED)) {
            return true;
        }
        if acts().any(|e| matches!(e.verb, SHUFFLE | SHUFFLED_BACK | DECK_DISCARDED)) {
            return false;
        }
        let decks = worlds.map(|s| &s.zones.own[p.index()].deck);
        let touched =
            acts().filter(|e| matches!(e.verb, TAKEN | TAKEN_OPENLY | TAKEN_TO_MAT | PUT_ON_DECK)).filter_map(|e| e.at);
        let still = touched.chain(decks.map(|d| d.len)).min().unwrap_or(0);
        let shown: Vec<Place> = reads
            .iter()
            .flat_map(|r| r.shown.iter().zip(places(&r.shown)))
            .filter(|(e, _)| e.player == p)
            .map(|(_, place)| place)
            .collect();
        (0..still).any(|ix| {
            let [x, y] = decks.map(|d| d.cells[ix as usize].card().filter(|(_, seen)| seen.by(viewer)).map(|(k, _)| k));
            x != y && !shown.contains(&Place::Deck(ix))
        })
    })
}

/// Whether the cards that left the decks face up, which the viewer saw, tell the worlds apart, and
/// explain every deck mark that differs: a kind one world marks more often is one of which the
/// other world lost a marked card. Those acts explain it also when a later shuffle forgot where the
/// cards went (Lookout twice, its first discard the known card in one world only). A mark that
/// no lost card stands against came from no act.
fn known_card_left(worlds: [&State; 2], viewer: Player, reads: [&Read; 2]) -> bool {
    let sum = |c: Counts, e: &Shown| e.cards.iter().fold(c, |c, (k, n)| c.with(k, c.get(k) + n));
    let left = |r: &Read, p: Player, of: fn(&Shown) -> bool| {
        r.shown.iter().filter(|e| e.player == p && of(e)).fold(Counts::default(), sum)
    };
    let known = |s: &State, p: Player| {
        let deck = &s.zones.own[p.index()].deck;
        let marked =
            deck.cells[..deck.len as usize].iter().filter_map(|c| c.card().filter(|(_, seen)| seen.by(viewer)));
        marked.fold(Counts::default(), |c, (k, _)| c.with(k, c.get(k) + 1))
    };
    let players = [Player::P0, Player::P1];
    let openly = |r| players.map(|p| left(r, p, |e| e.verb == TAKEN_OPENLY));
    let [va, vb] = worlds.map(|s| visible(s, viewer));
    va.waiting == vb.waiting
        && openly(reads[0]) != openly(reads[1])
        && players.into_iter().all(|p| {
            let [x, y] = worlds.map(|s| known(s, p));
            let [lost_x, lost_y] =
                reads.map(|r| left(r, p, |e| matches!(e.verb, TAKEN | TAKEN_OPENLY | TAKEN_TO_MAT) && e.moved > 0));
            Slot::all().all(|k| x.get(k) <= y.get(k) + lost_y.get(k) && y.get(k) <= x.get(k) + lost_x.get(k))
        })
}

/// The verdict on worlds `a` and `b` after a step the viewer reads apart (`visible`, or the
/// step's reads). With the observations equal and more than forgotten cards between the reads,
/// it fails: the viewer can tell and the observations agree. When the two states are equal, the
/// message says only what was seen, because either side can be at fault: the reading may read
/// something no state keeps, or the engine may have shown something during the step, or failed
/// to record what it showed, that the equal states no longer carry.
fn read_apart(a: &State, b: &State, viewer: Player, read_a: &Read, read_b: &Read) -> Result<Apart, &'static str> {
    let [read_a, read_b] = &answers_forgotten_together([read_a, read_b]);
    let (va, vb) = (visible(a, viewer), visible(b, viewer));
    if a.observe(viewer) != b.observe(viewer) {
        let [ra, rb] = [read_a, read_b].map(|r| lasting(&forgotten_by_famine(r)));
        // An act that does not last can still have ended a mark of the hand (a top discarded from
        // it, then shuffled), so it explains a difference anywhere but in the decks.
        let told = known_card_left([a, b], viewer, [read_a, read_b]);
        if va != vb && va.but_the_marks(&vb) && ra == rb && !told || marked_unshown([a, b], viewer, [&ra, &rb]) {
            Err("the marks of a deck or of the set-aside cards tell the worlds apart, and no act of the step showed the viewer why")
        } else {
            Ok(Apart::Observed)
        }
    } else if let Some([ra, rb]) = alike([a, b], viewer, [read_a, read_b]).filter(|_| va == vb) {
        let without = |read, s| in_one_hand(&but_the_held(&lasting(read), s, viewer));
        Ok(Apart::Forgotten { famine: without(&ra, a) != without(&rb, b) })
    } else if a == b {
        Err("the reads of the step differ on equal states (either the reading reads something no state keeps, or the \
             engine showed something or failed to record something during the step: read the pair before deciding \
             what to fix)")
    } else {
        Err("the viewer can tell, the observations agree")
    }
}

/// One world stepped with `c`: its next state, its chance after the step, and what the step
/// showed. An error when `c` is not offered or the frame-by-frame run ends elsewhere than
/// `State::step`.
type Stepped = (State, WorldChance, Vec<Shown>, Journal);

/// One world stepped with `c`, and the acts of the step (`Journal`), from which each player's
/// log is read.
fn world_step(s: &State, chance: &WorldChance, c: Choice) -> Result<Stepped, String> {
    let (mut x, mut xc) = (*s, chance.clone());
    let shown = step_seen(&mut x, c, &mut xc, chance.viewer).map_err(|e| format!("the checker chose {c:?}: {e:?}"))?;
    let mut y = *s;
    let mut yc = Watched { inner: chance.clone(), journal: Journal::default() };
    y.step(c, &mut yc).map_err(|e| format!("the checker chose {c:?}: {e:?}"))?;
    if x != y {
        return Err(format!("{c:?}: the frame-by-frame run ends elsewhere than State::step"));
    }
    Ok((x, xc, shown, yc.journal))
}

/// What `viewer`'s log shows of one step: the choice when it is the viewer's, then the acts.
fn log_of(viewer: Player, d: Decision, c: Choice, journal: &Journal) -> Vec<Entry> {
    let mut out: Vec<Entry> =
        shows_choice(d.actor, d.kind.asker, viewer).then_some(Entry::Chose(c)).into_iter().collect();
    out.extend(journal.seen_by(viewer));
    out
}

/// The answer to a phase's own decision, which every player sees given: a card played, every
/// Treasure played at once, a card bought, or the phase ended. The engine pauses inside "play
/// all" for a Silver's window, so at that pause the answer is not yet shown by the cards in
/// play. Other answers show only through what their steps move.
fn public_answer(d: &Decision, c: Choice) -> Option<Answer> {
    let plays = matches!(d.kind.asker, Asker::Turn(Phase::Action | Phase::Treasure | Phase::Night));
    (matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0)
        .then_some(Answer { choice: c, plays_of: plays.then_some(d.subject) })
}

/// A public answer, and for the answer of a phase that plays cards (Action, Treasure, Night),
/// the player whose cards it plays.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Answer {
    choice: Choice,
    plays_of: Option<Player>,
}

/// The card a choice plays: an Action or a Treasure by name, a card Throne Room plays, the card
/// Vassal turned up, or the card Courier plays from the discard pile.
fn played(d: &Decision, c: Choice) -> Option<CardId> {
    match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(Phase::Action | Phase::Treasure), 0, Choice::Card(card)) => Some(card),
        (Asker::Card(by), 0, Choice::Card(card)) if by == id::THRONE_ROOM => Some(card),
        (Asker::Card(by), 1, Choice::Card(card)) if by == id::VASSAL => Some(card),
        (Asker::Card(by), step, Choice::Card(card)) if crate::selfcheck::plays_picked(by, step).is_some() => Some(card),
        (Asker::Card(by), 0, Choice::Card(card)) if by == id::COURIER => Some(card),
        _ => None,
    }
}

/// The two worlds of pair `i`, and how to step them. `script` holds choices taken before the
/// agent's, each at the first decision whose choices are the same in both worlds and include it.
struct Pair {
    i: u64,
    worlds: [State; 2],
    chances: (WorldChance, WorldChance),
    viewer: Player,
    pick: Agent,
    script: Vec<Choice>,
}

/// Steps both worlds of `pair`. At every step the worlds are read with `visible`, with what the
/// last step showed (`Shown`), and with `counter_differing`. While the viewer reads the same,
/// every public counter and the observations must be equal; at the first step where the viewer
/// reads a difference, the observations must differ (`read_apart`). The viewer's legal choices
/// are the same in both worlds, or the viewer could tell them apart; so are the other player's
/// when the worlds offer the same, and then both take one choice. When the other player's
/// choices differ (their hands differ), each world takes its own: every pair of choices is
/// tried, and one is taken among those after which the viewer reads the same but for the marks of
/// the decks and of the cards that wait (a mark that shows the hidden choice must not steer it);
/// with none, a pair at random, and the pair counts as unmatched.
fn step_both(pair: Pair, agent: &mut Rng, r: &mut TwoWorlds) {
    let Pair { i, worlds: [mut a, mut b], chances: (mut ca, mut cb), viewer, pick, mut script } = pair;
    r.differ_at_start += u64::from(a != b);
    let (mut read_a, mut read_b): (Read, Read) = (Read::default(), Read::default());
    let mut logs: Option<(Vec<Entry>, Vec<Entry>)> = None;
    let mut unmatched = false;
    let mut last = String::from("the setup");
    let fail = |r: &mut TwoWorlds, what: String| {
        r.first_failure.get_or_insert_with(|| format!("pair {i}: {what}"));
    };
    loop {
        let (oa, ob) = (a.observe(viewer), b.observe(viewer));
        let at = a.decision().map_or_else(|| "the end".to_string(), |d| kind_name(&d));
        if oa.unreached() + ob.unreached() > 0 {
            fail(r, format!("a frame field the observation left in place, at {at} after {last}"));
            break;
        }
        let possessed = (a.turn.kind == TurnKind::Possessed).then(|| usize::from(a.turn.player == viewer));
        if visible(&a, viewer) != visible(&b, viewer) || read_a != read_b {
            r.told_apart += 1;
            if let Some(role) = possessed {
                r.possessed_told_apart[role] += 1;
            }
            match read_apart(&a, &b, viewer, &read_a, &read_b) {
                Ok(Apart::Observed) => r.observations_differ += 1,
                Ok(Apart::Forgotten { famine }) => {
                    r.forgotten += 1;
                    r.forgotten_by_famine += u64::from(famine);
                }
                Err(what) => fail(r, format!("{what}, at {at} after {last}")),
            }
            break;
        }
        if let Some(field) = counter_differing(&a, &b, viewer) {
            r.counters_differ += 1;
            fail(r, format!("the public counter `{field}` differs while the zones the viewer sees are equal"));
            break;
        }
        r.compared += 1;
        if let Some(role) = possessed {
            r.possessed_compared[role] += 1;
        }
        r.outpost_compared += u64::from(a.turn.kind == TurnKind::Outpost);
        if oa == ob {
            r.equal += 1;
            if let Some((log_a, log_b)) = &logs {
                r.logs_compared += 1;
                if log_a != log_b {
                    let at_entry =
                        log_a.iter().zip(log_b).position(|(x, y)| x != y).unwrap_or(log_a.len().min(log_b.len()));
                    fail(
                        r,
                        format!(
                            "the viewer's logs differ where the observations are equal, at {at} after {last}: {:?} against {:?}",
                            log_a.get(at_entry),
                            log_b.get(at_entry)
                        ),
                    );
                    break;
                }
            }
        } else {
            let field = oa.first_difference(&ob).unwrap_or_default();
            fail(
                r,
                format!(
                    "the observations differ where the viewer reads no difference, at {at} after {last}, in {field}"
                ),
            );
            break;
        }
        let Some(d) = a.decision() else {
            r.finished += 1;
            break;
        };
        if a.turn.number > 400 {
            break;
        }
        let (la, lb) = (a.legal(), b.legal());
        let own = d.actor == viewer;
        let next = if la == lb {
            let c = match script.first() {
                Some(&c) if la.contains(c) => script.remove(0),
                _ if own => choose(pick, d, &la, agent),
                _ => other_choice(pick, d, &la, agent),
            };
            match (world_step(&a, &ca, c), world_step(&b, &cb, c)) {
                (Ok(x), Ok(y)) => (c, (x, public_answer(&d, c), c), (y, public_answer(&d, c), c)),
                (Err(e), _) | (_, Err(e)) => {
                    fail(r, format!("at {at}: {e}"));
                    break;
                }
            }
        } else if own {
            fail(r, format!("the viewer's legal choices differ at {at} while it reads no difference"));
            break;
        } else {
            r.own_choices += 1;
            let mut options = [Vec::new(), Vec::new()];
            for (out, (s, chance, legal)) in options.iter_mut().zip([(&a, &ca, &la), (&b, &cb, &lb)]) {
                for &c in legal.as_slice() {
                    match world_step(s, chance, c) {
                        Ok(x) => out.push((c, x)),
                        Err(e) => fail(r, format!("at {at}: {e}")),
                    }
                }
            }
            if r.first_failure.is_some() {
                break;
            }
            let reads = |(c, x): &(Choice, Stepped)| {
                (visible(&x.0, viewer), Read { answer: public_answer(&d, *c), shown: x.2.clone() })
            };
            let reads_b: Vec<_> = options[1].iter().map(reads).collect();
            let mut matching = Vec::new();
            for (ia, xa) in options[0].iter().enumerate() {
                let reads_a = reads(xa);
                for (ib, (_, y)) in options[1].iter().enumerate() {
                    let (seen, read) = &reads_b[ib];
                    let alike = reads_a.0.but_the_marks(seen) && reads_a.1 == *read;
                    if alike && counter_differing(&xa.1 .0, &y.0, viewer).is_none() {
                        matching.push((ia, ib));
                    }
                }
            }
            let (ia, ib) = if matching.is_empty() {
                unmatched = true;
                (agent.below(options[0].len() as u32) as usize, agent.below(options[1].len() as u32) as usize)
            } else {
                matching[agent.below(matching.len() as u32) as usize]
            };
            let [mut xs, mut ys] = options;
            let (c, x) = xs.swap_remove(ia);
            let (cy, y) = ys.swap_remove(ib);
            (c, (x, public_answer(&d, c), c), (y, public_answer(&d, cy), cy))
        };
        let (c, ((na, nca, sa, ja), answer_a, choice_a), ((nb, ncb, sb, jb), answer_b, choice_b)) = next;
        logs = Some((log_of(viewer, d, choice_a, &ja), log_of(viewer, d, choice_b, &jb)));
        *r.by_kind.entry((kind_name(&d), own)).or_default() += 1;
        if let Choice::Card(id) = c {
            *r.by_card.entry(id).or_default() += 1;
        }
        if let Some(card) = played(&d, c) {
            *r.plays.entry((card, own)).or_default() += 1;
            if d.kind.asker == Asker::Card(id::THRONE_ROOM) {
                *r.throned.entry((card, own)).or_default() += 1;
            }
        }
        last = format!("{} {c:?}", kind_name(&d));
        (a, ca, b, cb) = (na, nca, nb, ncb);
        (read_a, read_b) = (Read { answer: answer_a, shown: sa }, Read { answer: answer_b, shown: sb });
    }
    r.unmatched += u64::from(unmatched);
}

/// `pairs` pairs of games stepped from their setup. Each pair has one kingdom, one rule set and
/// one viewer; the other player's deck cards come from each world's own stream (`WorldChance`),
/// so the worlds differ in the other player's hidden cards from the first draw.
pub fn two_worlds(pairs: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
    worlds(Worlds::Two, par::threads(), pairs, seed, pool)
}

fn two_worlds_in(range: Range<u64>, seed: u64, pool: &[&str], r: &mut TwoWorlds) {
    for i in range {
        r.pairs += 1;
        let mut agent = Rng::new(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let kingdom = kingdom_of(i, &mut agent, pool);
        let rules = Rules { auto_single: i % 4 == 3 };
        let viewer = if i % 2 == 0 { Player::P0 } else { Player::P1 };
        let pick = if i % 3 == 0 { Agent::Uniform } else { Agent::Greedy };
        let (mut ca, mut cb) = WorldChance::pair(viewer, &mut agent);
        // Both worlds start with the same card on top of a shuffled pile.
        let differ = std::mem::take(&mut ca.piles_differ);
        cb.piles_differ = false;
        let a = kingdom.start(rules, &mut ca).expect("a kingdom setup runs");
        let b = kingdom.start(rules, &mut cb).expect("a kingdom setup runs");
        (ca.piles_differ, cb.piles_differ) = (differ, differ);
        step_both(Pair { i, worlds: [a, b], chances: (ca, cb), viewer, pick, script: Vec::new() }, &mut agent, r);
    }
}

/// `pairs` pairs of worlds sampled from one observation. Each pair plays one game to a decision
/// drawn at random (up to 159 decisions in), observes it for one viewer, determinizes that
/// observation with two seeds, checks that each sample observes as the observation it came
/// from, and steps the two samples as `two_worlds` does. The samples start mid-game with the
/// other player's hidden cards, their unseen deck positions and the viewer's own unseen
/// positions dealt apart, which a pair stepped from its setup reaches only by its own draws.
pub fn sampled_worlds(pairs: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
    worlds(Worlds::Sampled, par::threads(), pairs, seed, pool)
}

fn sampled_worlds_in(range: Range<u64>, seed: u64, pool: &[&str], r: &mut TwoWorlds) {
    for i in range {
        let mut agent = Rng::new(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5a3b_1ed0);
        let kingdom = kingdom_of(i, &mut agent, pool);
        let rules = Rules { auto_single: i % 3 == 0 };
        let viewer = if i % 2 == 0 { Player::P0 } else { Player::P1 };
        let pick = if i % 4 == 1 { Agent::Greedy } else { Agent::Uniform };
        let mut chance = Capped::new(agent.next_u64(), cap(400));
        let mut real = kingdom.start(rules, &mut chance).expect("a kingdom setup runs");
        let mut depth = 0;
        for _ in 0..agent.below(160) {
            let Some(d) = real.decision() else { break };
            let c = choose(pick, d, &real.legal(), &mut agent);
            real.step(c, &mut chance).expect("a legal choice");
            depth += 1;
        }
        if real.decision().is_none() {
            continue;
        }
        r.pairs += 1;
        r.depth += depth;
        let obs = real.observe(viewer);
        let a = obs.determinize(&mut Rng::new(agent.next_u64()));
        let b = obs.determinize(&mut Rng::new(agent.next_u64()));
        if a.observe(viewer) != obs || b.observe(viewer) != obs {
            r.first_failure.get_or_insert_with(|| format!("pair {i}: a sample observes otherwise than its source"));
            continue;
        }
        let chances = WorldChance::pair(viewer, &mut agent);
        step_both(Pair { i, worlds: [a, b], chances, viewer, pick, script: Vec::new() }, &mut agent, r);
    }
}

/// One card of `cards`, each card equally likely, taken out.
fn take_one(rng: &mut Rng, cards: &mut Counts) -> Slot {
    let mut n = rng.below(u32::from(cards.total()));
    let (k, _) = cards
        .iter()
        .find(|&(_, c)| {
            let here = n < u32::from(c);
            n = n.saturating_sub(u32::from(c));
            here
        })
        .expect("a card left");
    *cards = cards.with(k, cards.get(k) - 1);
    k
}

/// `s` with the other player's hidden cards outside the hand dealt again at random: the hidden
/// part of the discard pile, the deck positions the viewer has not seen, and the unknown part
/// of the deck. The viewer observes it as it observes `s`.
fn dealt_again_but_the_hand(s: &State, viewer: Player, rng: &mut Rng) -> State {
    let mut t = *s;
    let o = &mut t.zones.own[viewer.other().index()];
    let mut cards = o.deck.pool;
    let mut add = |k: Slot, n: u8| cards = cards.with(k, cards.get(k) + n);
    for (k, n) in o.discard.iter() {
        add(k, n - o.discard_seen.get(k));
    }
    let unseen: Vec<usize> = (0..o.deck.len as usize)
        .filter(|&ix| o.deck.cells[ix].card().is_some_and(|(_, seen)| !seen.by(viewer)))
        .collect();
    for &ix in &unseen {
        if let Some((k, _)) = o.deck.cells[ix].card() {
            add(k, 1);
        }
    }
    let hidden_discard = o.discard.total() - o.discard_seen.total();
    o.discard = o.discard_seen;
    for _ in 0..hidden_discard {
        let k = take_one(rng, &mut cards);
        o.discard = o.discard.with(k, o.discard.get(k) + 1);
    }
    for ix in unseen {
        if let Some((_, seen)) = o.deck.cells[ix].card() {
            o.deck.cells[ix] = Cell::known(take_one(rng, &mut cards), seen);
        }
    }
    o.deck.pool = cards;
    t
}

/// `pairs` pairs of worlds that share the other player's hand. Each pair plays one game to a
/// decision drawn at random (up to 159 decisions in) and on to the next Action decision of the
/// other player that can play a card, determinizes the viewer's observation there, and deals the other player's hidden
/// cards outside the hand again for the second world (`dealt_again_but_the_hand`). The two
/// worlds then play that turn alike for as long as the other player plays from the shared hand,
/// which worlds whose hands differ rarely do, so the other player's plays reach the comparison.
/// The checks are those of `two_worlds`.
pub fn hand_worlds(pairs: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
    worlds(Worlds::Hand, par::threads(), pairs, seed, pool)
}

fn hand_worlds_in(range: Range<u64>, seed: u64, pool: &[&str], r: &mut TwoWorlds) {
    for i in range {
        let mut agent = Rng::new(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x4a1d_0b5e);
        let kingdom = kingdom_of(i, &mut agent, pool);
        let rules = Rules { auto_single: i % 3 == 0 };
        let viewer = if i % 2 == 0 { Player::P0 } else { Player::P1 };
        let pick = if i % 4 == 1 { Agent::Greedy } else { Agent::Uniform };
        let mut chance = Capped::new(agent.next_u64(), cap(400));
        let mut real = kingdom.start(rules, &mut chance).expect("a kingdom setup runs");
        let other_acts = |s: &State| {
            let action =
                |d: Decision| d.actor != viewer && d.kind.asker == Asker::Turn(Phase::Action) && d.kind.step == 0;
            s.decision().is_some_and(action) && s.legal().as_slice().iter().any(|c| matches!(c, Choice::Card(_)))
        };
        let (mut left, mut depth) = (agent.below(160), 0);
        while let Some(d) = real.decision() {
            if (left == 0 && other_acts(&real)) || real.turn.number > 400 {
                break;
            }
            left = left.saturating_sub(1);
            let c = choose(pick, d, &real.legal(), &mut agent);
            real.step(c, &mut chance).expect("a legal choice");
            depth += 1;
        }
        if !other_acts(&real) {
            continue;
        }
        r.pairs += 1;
        r.depth += depth;
        let obs = real.observe(viewer);
        let a = obs.determinize(&mut Rng::new(agent.next_u64()));
        let b = dealt_again_but_the_hand(&a, viewer, &mut agent);
        if a.observe(viewer) != obs || b.observe(viewer) != obs || b.zones.violation().is_some() {
            r.first_failure.get_or_insert_with(|| format!("pair {i}: a world observes otherwise than its source"));
            continue;
        }
        let chances = WorldChance::pair(viewer, &mut agent);
        step_both(Pair { i, worlds: [a, b], chances, viewer, pick, script: Vec::new() }, &mut agent, r);
    }
}

/// `pairs` pairs of worlds around a possessed turn. Each pair plays a kingdom with Possession
/// with the greedy agent, which buys and plays it, until the first decision inside a possessed
/// turn (pairs that reach none within 400 turns are skipped). Half the pairs sample the viewer's
/// observation there, where the possessor already sees the possessed player's hand, so the worlds
/// differ only in cards the possessor may not know; the other half sample it at the last
/// decision before that turn, so the worlds also differ in the hand the possessor is about to
/// see. The viewer is the possessor in half of each, the possessed player in the other half. The
/// checks are those of `two_worlds`. An empty report for a pool without Possession.
pub fn possessed_worlds(pairs: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
    worlds(Worlds::Possessed, par::threads(), pairs, seed, pool)
}

fn possessed_worlds_in(range: Range<u64>, seed: u64, pool: &[&str], r: &mut TwoWorlds) {
    if !pool.contains(&"Possession") {
        return;
    }
    for i in range {
        let mut agent = Rng::new(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x9055_e55e);
        let kingdom = random_kingdom_with(&mut agent, pool, "Possession");
        let rules = Rules { auto_single: i % 3 == 0 };
        let inside = i % 4 >= 2;
        let mut chance = Capped::new(agent.next_u64(), cap(400));
        let mut real = kingdom.start(rules, &mut chance).expect("a kingdom setup runs");
        let (mut before, mut depth) = (real, 0);
        while let Some(d) = real.decision() {
            if real.turn.kind == TurnKind::Possessed || real.turn.number > 400 {
                break;
            }
            before = real;
            let c = choose(Agent::Greedy, d, &real.legal(), &mut agent);
            real.step(c, &mut chance).expect("a legal choice");
            depth += 1;
        }
        if real.turn.kind != TurnKind::Possessed || real.decision().is_none() {
            continue;
        }
        let viewer = if i % 2 == 0 { real.turn.controller } else { real.turn.player };
        let start = if inside { real } else { before };
        r.pairs += 1;
        r.depth += depth;
        let obs = start.observe(viewer);
        let a = obs.determinize(&mut Rng::new(agent.next_u64()));
        let b = obs.determinize(&mut Rng::new(agent.next_u64()));
        if a.observe(viewer) != obs || b.observe(viewer) != obs {
            r.first_failure.get_or_insert_with(|| format!("pair {i}: a sample observes otherwise than its source"));
            continue;
        }
        let chances = WorldChance::pair(viewer, &mut agent);
        let pair = Pair { i, worlds: [a, b], chances, viewer, pick: Agent::Greedy, script: Vec::new() };
        step_both(pair, &mut agent, r);
    }
}

/// `s` with the other player's deck positions that the viewer has not seen and whose kind is
/// fixed holding the same cards in another order, drawn at random. The viewer observes it as it
/// observes `s`.
fn reordered(s: &State, viewer: Player, rng: &mut Rng) -> State {
    let mut t = *s;
    let deck = &mut t.zones.own[viewer.other().index()].deck;
    let unseen: Vec<usize> =
        (0..deck.len as usize).filter(|&ix| deck.cells[ix].card().is_some_and(|(_, seen)| !seen.by(viewer))).collect();
    let mut cards = Counts::default();
    for &ix in &unseen {
        if let Some((k, _)) = deck.cells[ix].card() {
            cards = cards.with(k, cards.get(k) + 1);
        }
    }
    for ix in unseen {
        if let Some((_, seen)) = deck.cells[ix].card() {
            deck.cells[ix] = Cell::known(take_one(rng, &mut cards), seen);
        }
    }
    t
}

/// `pairs` pairs of worlds at a play of Throne Room on each card it can play, which the pairs
/// above reach only by luck (the one failure of seed 20261218 in 60,000 pairs was Throne Room on
/// Bandit). Pair `i` targets the Actions of the pool in turn, Throne Room on Throne Room
/// included; its kingdom holds Throne Room, the target and eight others of the pool: ten cards,
/// or nine when the target is Throne Room itself. The game is played to a decision drawn at
/// random (up to 159 decisions in) and on to the next Action decision with an Action left.
/// Throne Room and the target are gained into the hand of the player whose turn it is, in
/// public. The viewer is the player deciding in half of the pairs and the other player in the
/// other half; the player who is not the viewer looks at the top two, four, six or eight cards
/// of the deck, in private. The first world samples the viewer's observation. In half the pairs
/// of each target the second holds the same cards in those deck positions in another order
/// (`reordered`), so that the two plays turn up, draw or look at the same cards split
/// otherwise, as in the failure; in the other half it deals the other player's hidden cards
/// outside the hand again (`dealt_again_but_the_hand`), so that the plays meet other cards.
/// Both worlds play Throne Room on the target first (`Pair::script`) and go on as in
/// `two_worlds`, with its checks.
pub fn throne_worlds(pairs: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
    worlds(Worlds::Throne, par::threads(), pairs, seed, pool)
}

fn throne_worlds_in(range: Range<u64>, seed: u64, pool: &[&str], r: &mut TwoWorlds) {
    // The pool's landscapes (Way of the Mouse) are drawn after the piles (`with_ways`); a pool
    // without one draws the kingdoms it drew before.
    let (cards, ways) = split_pool(pool);
    let pool = &cards[..];
    let action = |n: &&str| CardId::by_name(n).is_some_and(|c| info(c).types.has(Types::ACTION));
    let targets: Vec<&str> = pool.iter().copied().filter(action).collect();
    if !targets.contains(&"Throne Room") {
        return;
    }
    for i in range {
        let mut agent = Rng::new(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x7e70_2e00);
        let target = targets[(i / 4) as usize % targets.len()];
        let mut names = eight_beside(&["Throne Room", target], pool, &mut agent);
        if target == "Throne Room" {
            names.pop();
        }
        let kingdom = with_ways(&mut agent, &names, pool, &ways);
        let rules = Rules { auto_single: i % 3 == 0 };
        let pick = if i % 4 == 1 { Agent::Greedy } else { Agent::Uniform };
        let mut chance = Capped::new(agent.next_u64(), cap(400));
        let mut real = kingdom.start(rules, &mut chance).expect("a kingdom setup runs");
        let (d, depth) = to_an_action(&mut real, pick, &mut agent, &mut chance);
        let Some(d) = d else { continue };
        let script: Vec<Choice> =
            [id::THRONE_ROOM, CardId::by_name(target).expect("a card")].map(Choice::Card).to_vec();
        let gained = script.iter().all(|&c| {
            let Choice::Card(card) = c else { return false };
            gained_to_hand(&mut real, d.subject, d.actor, card, &mut chance)
        });
        if !gained {
            continue;
        }
        let viewer = if i % 2 == 0 { d.actor } else { d.actor.other() };
        let other = viewer.other();
        let look = Move::Look(2 + 2 * agent.below(4) as u8);
        real.zones.apply(&real.kinds, other, other, look, &mut chance);
        r.pairs += 1;
        r.depth += depth;
        let obs = real.observe(viewer);
        let a = obs.determinize(&mut Rng::new(agent.next_u64()));
        let b = if i / 2 % 2 == 0 {
            reordered(&a, viewer, &mut agent)
        } else {
            dealt_again_but_the_hand(&a, viewer, &mut agent)
        };
        if a.observe(viewer) != obs || b.observe(viewer) != obs || b.zones.violation().is_some() {
            r.first_failure.get_or_insert_with(|| format!("pair {i}: a world observes otherwise than its source"));
            continue;
        }
        let chances = WorldChance::pair(viewer, &mut agent);
        step_both(Pair { i, worlds: [a, b], chances, viewer, pick, script }, &mut agent, r);
    }
}

/// `must` after eight others of `pool`, or as many as it has.
fn eight_beside<'a>(must: &[&'a str], pool: &[&'a str], rng: &mut Rng) -> Vec<&'a str> {
    let mut names: Vec<&str> = pool.iter().copied().filter(|n| !must.contains(n)).collect();
    let n = 8.min(names.len());
    for j in 0..n {
        let k = j + rng.below((names.len() - j) as u32) as usize;
        names.swap(j, k);
    }
    names.truncate(n);
    names.extend(must);
    names
}

/// Plays on to a decision drawn at random (up to 159 decisions in) and from there to the next Action
/// decision with an Action left, which it returns with the number of decisions taken.
fn to_an_action(s: &mut State, pick: Agent, agent: &mut Rng, chance: &mut Capped) -> (Option<Decision>, u64) {
    let acts = |s: &State| {
        let action = |d: Decision| d.kind.asker == Asker::Turn(Phase::Action) && d.kind.step == 0;
        s.turn.actions > 0 && s.decision().is_some_and(action)
    };
    let (mut left, mut depth) = (agent.below(160), 0);
    while let Some(d) = s.decision() {
        if (left == 0 && acts(s)) || s.turn.number > 400 {
            break;
        }
        left = left.saturating_sub(1);
        let c = choose(pick, d, &s.legal(), agent);
        s.step(c, chance).expect("a legal choice");
        depth += 1;
    }
    (s.decision().filter(|_| acts(s)), depth)
}

/// `p`, whose turn `ctl` plays, gains `card` into the hand, in public. False when none is left.
fn gained_to_hand(s: &mut State, p: Player, ctl: Player, card: CardId, chance: &mut Capped) -> bool {
    let Some(k) = s.slot_of(card) else { return false };
    s.zones.apply(&s.kinds, p, ctl, Move::Gain(k, GainTo::Hand), chance).moved == 1
}

/// `pairs` pairs of worlds in which the other player discards several cards at once, some of which
/// act when discarded. The viewer sees one of the cards and that a question is asked, and may not
/// learn how many more will ask: the pairs above reach two such worlds under one top card about once
/// in ten thousand, even in kingdoms of cards that discard. The kingdom holds Militia, one card of
/// the pool with an effect of its own when discarded, and eight others. The game is played as for
/// `throne_worlds`; the player to act gains a Militia and is the viewer, and the other player gains
/// three of the cards into their hand in public, where both worlds hold them; the rest of that
/// player's hidden cards each world deals at random. Both worlds play Militia first and go on as in
/// `two_worlds`, with its checks.
pub fn discard_worlds(pairs: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
    worlds(Worlds::Discard, par::threads(), pairs, seed, pool)
}

fn discard_worlds_in(range: Range<u64>, seed: u64, pool: &[&str], r: &mut TwoWorlds) {
    let (cards, ways) = split_pool(pool);
    let pool = &cards[..];
    let acts = |n: &&str| CardId::by_name(n).is_some_and(|c| crate::setup::has_own_trigger(c, When::Discard));
    let targets: Vec<&str> = pool.iter().copied().filter(acts).collect();
    if targets.is_empty() || !pool.contains(&"Militia") {
        return;
    }
    for i in range {
        let mut agent = Rng::new(seed ^ i.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xd15c_a4d0);
        let target = targets[i as usize % targets.len()];
        let names = eight_beside(&["Militia", target], pool, &mut agent);
        let kingdom = with_ways(&mut agent, &names, pool, &ways);
        let rules = Rules { auto_single: i % 3 == 0 };
        let pick = if i % 4 == 1 { Agent::Greedy } else { Agent::Uniform };
        let mut chance = Capped::new(agent.next_u64(), cap(400));
        let mut real = kingdom.start(rules, &mut chance).expect("a kingdom setup runs");
        let (d, depth) = to_an_action(&mut real, pick, &mut agent, &mut chance);
        let Some(viewer) = d.filter(|d| d.actor == d.subject).map(|d| d.actor) else { continue };
        let other = viewer.other();
        let card = CardId::by_name(target).expect("a card");
        let three = (0..3).all(|_| gained_to_hand(&mut real, other, other, card, &mut chance));
        if !three || !gained_to_hand(&mut real, viewer, viewer, id::MILITIA, &mut chance) {
            continue;
        }
        r.pairs += 1;
        r.depth += depth;
        let obs = real.observe(viewer);
        let [a, b] = [(); 2].map(|()| obs.determinize(&mut Rng::new(agent.next_u64())));
        if a.observe(viewer) != obs || b.observe(viewer) != obs {
            r.first_failure.get_or_insert_with(|| format!("pair {i}: a sample observes otherwise than its source"));
            continue;
        }
        let chances = WorldChance::pair(viewer, &mut agent);
        let script = vec![Choice::Card(id::MILITIA)];
        step_both(Pair { i, worlds: [a, b], chances, viewer, pick, script }, &mut agent, r);
    }
}

impl TwoWorlds {
    /// Adds the tally of the pairs after this one's: counts are sums, the maps are summed by
    /// key (their printed order is the keys', not the order they were filled in), and the first
    /// failure stays the earlier one's.
    fn absorb(&mut self, later: TwoWorlds) {
        let TwoWorlds {
            check: _,
            pairs,
            differ_at_start,
            depth,
            compared,
            equal,
            told_apart,
            observations_differ,
            forgotten,
            forgotten_by_famine,
            counters_differ,
            finished,
            own_choices,
            unmatched,
            possessed_compared,
            outpost_compared,
            possessed_told_apart,
            by_kind,
            by_card,
            plays,
            throned,
            logs_compared,
            first_failure,
        } = later;
        self.logs_compared += logs_compared;
        self.pairs += pairs;
        self.differ_at_start += differ_at_start;
        self.depth += depth;
        self.compared += compared;
        self.equal += equal;
        self.told_apart += told_apart;
        self.observations_differ += observations_differ;
        self.forgotten += forgotten;
        self.forgotten_by_famine += forgotten_by_famine;
        self.counters_differ += counters_differ;
        self.finished += finished;
        self.own_choices += own_choices;
        self.unmatched += unmatched;
        for (n, x) in self.possessed_compared.iter_mut().zip(possessed_compared) {
            *n += x;
        }
        self.outpost_compared += outpost_compared;
        for (n, x) in self.possessed_told_apart.iter_mut().zip(possessed_told_apart) {
            *n += x;
        }
        for (k, n) in by_kind {
            *self.by_kind.entry(k).or_default() += n;
        }
        for (k, n) in by_card {
            *self.by_card.entry(k).or_default() += n;
        }
        for (k, n) in plays {
            *self.plays.entry(k).or_default() += n;
        }
        for (k, n) in throned {
            *self.throned.entry(k).or_default() += n;
        }
        if self.first_failure.is_none() {
            self.first_failure = first_failure;
        }
    }
}

/// The checks that step pairs of worlds.
#[derive(Clone, Copy, Debug)]
enum Worlds {
    Two,
    Sampled,
    Hand,
    Possessed,
    Throne,
    Discard,
}

impl Worlds {
    fn name(self) -> &'static str {
        match self {
            Worlds::Two => "two_worlds",
            Worlds::Sampled => "sampled_worlds",
            Worlds::Hand => "hand_worlds",
            Worlds::Possessed => "possessed_worlds",
            Worlds::Throne => "throne_worlds",
            Worlds::Discard => "discard_worlds",
        }
    }

    fn play(self, range: Range<u64>, seed: u64, pool: &[&str], r: &mut TwoWorlds) {
        match self {
            Worlds::Two => two_worlds_in(range, seed, pool, r),
            Worlds::Sampled => sampled_worlds_in(range, seed, pool, r),
            Worlds::Hand => hand_worlds_in(range, seed, pool, r),
            Worlds::Possessed => possessed_worlds_in(range, seed, pool, r),
            Worlds::Throne => throne_worlds_in(range, seed, pool, r),
            Worlds::Discard => discard_worlds_in(range, seed, pool, r),
        }
    }
}

fn worlds(which: Worlds, threads: usize, pairs: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
    sharded(which.name(), threads, pairs, |range, r| which.play(range, seed, pool, r))
}

/// The tally of `pairs` pairs played by `play`, which adds the pairs of a range to a tally, on
/// `threads` threads: the tally one thread would build.
///
/// A pair's own steps read nothing of the pairs before it, with one exception: `step_both` stops
/// a pair at its first step where the two worlds took choices of their own once the tally holds
/// a failure, whichever pair it came from (`r.first_failure.is_some()`). The ranges are first
/// played as if no pair before them had failed. If one holds a failure, the ranges after the
/// first such one are played again from a tally that holds a failure already (a placeholder:
/// the merge never reads it, because the failure that is there comes from an earlier range).
/// The ranges up to and including that one were played from the tally they would have had.
fn sharded(
    check: &'static str,
    threads: usize,
    pairs: u64,
    play: impl Fn(Range<u64>, &mut TwoWorlds) + Sync,
) -> TwoWorlds {
    let ranges = par::ranges(pairs, threads);
    let tally = |range: Range<u64>, failed_before: bool| {
        let mut r = TwoWorlds { check, first_failure: failed_before.then(String::new), ..TwoWorlds::default() };
        play(range, &mut r);
        r
    };
    let mut parts = par::map(&ranges, threads, |range| tally(range, false));
    if let Some(first) = parts.iter().position(|p| p.first_failure.is_some()) {
        parts.truncate(first + 1);
        parts.extend(par::map(&ranges[first + 1..], threads, |range| tally(range, true)));
    }
    let mut r = TwoWorlds { check, ..TwoWorlds::default() };
    for part in parts {
        r.absorb(part);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::KINGDOM_CARDS;

    const PAIRS: u64 = 500;
    const COMPARED: u64 = 40_000;

    /// The card the last Sun brings comes in the middle of a Poet, with the questions and the Hexes of
    /// its gain: the reveal after them is the Poet's, however it is played. One that Kind Emperor or a
    /// Rustic Village made is nobody's.
    #[test]
    fn the_reveal_after_the_last_sun_s_card_is_the_omen_s() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let reveal = Frame::Engine(EngineFrame::Step(Step::RevealInPlace { player: P0, n: 1 }));
        let revealed = |mut g: Game, answers: &[CardId], viewer: Player| -> Vec<Counts> {
            let mut shown = Vec::new();
            for &c in answers {
                shown.extend(step_seen(&mut g.s, card(c), &mut g.rng, viewer).expect("a legal answer"));
            }
            shown.iter().filter(|e| e.verb == IN_PLACE).map(|e| e.cards).collect()
        };
        let top = [id::COPPER, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD];
        // Kind Emperor's question, with `suns` left before `plays`.
        let asked = |suns: u8, omen: CardId, plays: &[CardId]| {
            let piles = [
                omen.name(),
                "Village",
                "Border Village",
                "Cursed Village",
                "Throne Room",
                "Royal Carriage",
                "Overlord",
            ];
            let k = crate::setup::Kingdom::from_names(&piles, &["Kind Emperor"]).expect("cards the loop runs");
            let mut g = Game::of(k, Rules::default(), 17);
            let hand = if plays[0] == omen { vec![omen] } else { vec![plays[0], omen] };
            g.arrange(P0, &hand, &top, &[], &[]);
            if plays.contains(&id::ROYAL_CARRIAGE) {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            g.set_hexes(&[id::MISERY]);
            g.action_phase();
            g.set_sun(suns);
            plays.iter().for_each(|&c| g.step(card(c)));
            assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::KIND_EMPEROR)), "{plays:?}");
            g
        };
        let poet = id::POET;
        for viewer in [P0, P1] {
            let g = asked(1, poet, &[poet]);
            let gold = vec![one(g.slot(id::GOLD))];
            for answers in [&[id::VILLAGE][..], &[id::BORDER_VILLAGE, id::SILVER], &[id::CURSED_VILLAGE]] {
                assert_eq!(revealed(g, answers, viewer), gold, "{answers:?}");
            }
            for (suns, plays) in [
                (1, [id::THRONE_ROOM, poet]),
                (2, [id::THRONE_ROOM, poet]),
                (2, [poet, id::ROYAL_CARRIAGE]),
                (1, [id::OVERLORD, poet]),
            ] {
                // The second Poet of a Throne Room whose first took the last Sun is in the step too.
                let times = if suns == 1 && plays[0] == id::THRONE_ROOM { 2 } else { 1 };
                let seen = revealed(asked(suns, poet, &plays), &[id::VILLAGE], viewer);
                assert_eq!(seen, gold.repeat(times), "{plays:?}");
            }
            let mut wrong = asked(1, id::RUSTIC_VILLAGE, &[id::RUSTIC_VILLAGE]);
            let ask = wrong.s.stack.pop().expect("the Emperor asks");
            wrong.s.stack.push(reveal);
            wrong.s.stack.push(ask);
            assert_eq!(revealed(wrong, &[id::VILLAGE], viewer), []);
        }
    }

    /// Only the cards of `DISCARDS_FACE_UP` may show the cards they discard at once.
    #[test]
    fn a_discard_of_several_is_face_up_only_for_the_cards_that_say_so() {
        let s = crate::selfcheck::kit::Game::new(&["Night Watchman"]).s;
        let st = Step::DiscardShown { from: Loc::Hand(Player::P0) };
        assert!(may_show(st, Some(id::SHEPHERD), &s));
        assert!(!may_show(st, Some(id::NIGHT_WATCHMAN), &s));
    }

    /// Acceptance 2 of the observation unit: at least 100,000 compared steps over at least 1,000
    /// pairs, every decision kind with each player deciding, every card of the default
    /// pool (`KINGDOM_CARDS`) and the basic cards named by a choice (100 times; Possession, which random agents buy late and pairs seldom reach,
    /// 20 times, and `possessed_worlds` covers its turns), and at every first visible difference
    /// the observations differ. Most pairs
    /// start as different worlds, and some are told apart (the second review of pull request 18,
    /// suggestion 2). `cargo test --release -- --nocapture two_worlds` prints the report.
    #[test]
    fn two_worlds_the_viewer_cannot_tell_apart_observe_the_same() {
        let r = two_worlds(1_200, 0x2_0bd5, &KINGDOM_CARDS);
        println!("{r}");
        assert_eq!(r.first_failure, None, "{r}");
        assert!(r.pairs >= 1_000 && r.compared >= 100_000, "{r}");
        assert_eq!(r.equal, r.compared, "{r}");
        assert_eq!(r.observations_differ + r.forgotten, r.told_apart, "{r}");
        assert!(r.forgotten * 5 <= r.told_apart, "{r}");
        assert_eq!(r.counters_differ, 0, "{r}");
        assert!(r.differ_at_start * 2 >= r.pairs && r.told_apart > 0, "the worlds differ\n{r}");
        for phase in [Phase::Action, Phase::Treasure, Phase::Buy] {
            for own in [true, false] {
                let n = r.by_kind.get(&(format!("{phase:?}/0"), own)).copied().unwrap_or(0);
                assert!(n >= 1_000, "{phase:?} with the viewer deciding {own}: {n}\n{r}");
            }
        }
        let base = [id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::DUCHY, id::PROVINCE, id::CURSE];
        let kingdom = KINGDOM_CARDS.iter().map(|n| CardId::by_name(n).expect("a card"));
        let possession = r.by_card.get(&id::POSSESSION).copied().unwrap_or(0);
        assert!(possession >= 20, "Possession, which random agents reach late, named {possession} times\n{r}");
        for c in base.into_iter().chain(kingdom).filter(|&c| c != id::POSSESSION) {
            assert!(
                r.by_card.get(&c).copied().unwrap_or(0) >= 100,
                "{} named {:?} times\n{r}",
                c.name(),
                r.by_card.get(&c)
            );
        }
    }

    /// Throne Room on each card it can play, with the viewer playing it and watching it: every
    /// compared step equal, every pair told apart with differing observations or only forgotten
    /// cards, and each target played by Throne Room 15 times or more in each role. Reading the
    /// top a face-up discard showed, as before seed 20261218's fix, fails this at pair 564 (Throne
    /// Room on Bandit).
    #[test]
    fn throne_room_on_each_card_it_plays_observes_the_same_until_told_apart() {
        let r = throne_worlds(1_120, 0x7e70, &KINGDOM_CARDS);
        println!("{r}");
        assert!(r.clean(), "{r}");
        let actions = KINGDOM_CARDS.iter().map(|n| CardId::by_name(n).expect("a card"));
        for c in actions.filter(|&c| info(c).types.has(Types::ACTION)) {
            for own in [true, false] {
                let n = r.throned.get(&(c, own)).copied().unwrap_or(0);
                assert!(n >= 15, "Throne Room played {} {n} times with the viewer deciding {own}\n{r}", c.name());
            }
        }
        assert!(throne_worlds(10, 1, &["Village", "Smithy"]).pairs == 0, "no Throne Room in the pool");
    }

    /// Tunnels among cards discarded together: the viewer learns that one asks, and not how many.
    #[test]
    fn discard_worlds_leak_nothing() {
        let r = discard_worlds(300, 0xd15c, &crate::selfcheck::MOVED_POOL);
        println!("{r}");
        assert!(r.clean(), "{:?}", r.first_failure);
        assert!(r.pairs > 200, "{r}");
        assert!(discard_worlds(10, 1, &KINGDOM_CARDS).pairs == 0, "no card of the pool acts when discarded");
    }

    /// Pairs around a possessed turn: the same checks, with every compared step equal, and
    /// compared steps inside possessed turns with the viewer as the possessor and as the
    /// possessed player. Pairs sampled before the turn are told apart inside it when the
    /// possessor sees a hand that differs. The possessor sees every card the possessed player
    /// draws, so pairs with the possessor as the viewer are told apart at the first draw.
    #[test]
    fn worlds_around_a_possessed_turn_observe_the_same_until_told_apart() {
        let r = possessed_worlds(PAIRS, 0x9055, &KINGDOM_CARDS);
        println!("{r}");
        assert!(r.clean(), "{r}");
        assert!(r.pairs * 4 >= PAIRS, "{r}");
        assert!(r.possessed_compared[0] >= 50 && r.possessed_compared[1] >= 300, "{r}");
        assert!(r.possessed_told_apart[0] >= 20, "{r}");
        assert!(possessed_worlds(10, 1, &crate::selfcheck::BASE_SET).pairs == 0, "no Possession in the base set");
    }

    /// Two samples of one mid-game observation, stepped alike, observe the same while the
    /// viewer reads the same, agree on every public counter meanwhile, and observe differently
    /// from the first step at which the viewer can tell them apart. The samples are taken at
    /// least 40 decisions into the game on average (suggestion 3). The release example runs
    /// more pairs.
    #[test]
    fn two_samples_of_one_observation_observe_the_same_until_the_viewer_can_tell_them_apart() {
        let r = sampled_worlds(PAIRS, 0x5_a3b1, &KINGDOM_CARDS);
        println!("{r}");
        assert!(r.clean(), "{r}");
        assert!(r.pairs * 10 >= PAIRS * 9 && r.compared >= COMPARED, "{r}");
        assert!(r.differ_at_start * 2 >= r.pairs, "most samples start apart\n{r}");
        assert!(r.depth >= 40 * r.pairs, "samples taken deep enough in\n{r}");
    }

    /// The cards that look at a deck, reveal from it or turn a pile over, in every kingdom, and the
    /// Hexes in half of them: a card that shows more than its instructions say fails a pair.
    #[test]
    fn the_cards_that_look_or_reveal_show_only_what_they_may() {
        const LOOKING: [&str; 11] = [
            "Lookout",
            "Sea Chart",
            "Sentry",
            "Bandit",
            "Library",
            "Vassal",
            "Throne Room",
            "Bureaucrat",
            "Village",
            "Festival",
            "Werewolf",
        ];
        let reports = [two_worlds(1_200, 0x100c, &LOOKING), hand_worlds(1_200, 0x100c, &LOOKING)];
        for r in &reports {
            println!("{r}");
            assert!(r.clean(), "{r}");
        }
        for c in [id::LOOKOUT, id::SEA_CHART, id::SENTRY, id::WEREWOLF] {
            let n = [true, false].map(|own| reports.iter().filter_map(|r| r.plays.get(&(c, own))).sum::<u64>());
            assert!(n.iter().all(|&n| n >= 10), "{} played {n:?} times", c.name());
        }
    }

    /// Two worlds that share the other player's hand at its Action decision: the same checks,
    /// with the other player's plays compared.
    #[test]
    fn two_worlds_sharing_the_other_player_s_hand_observe_the_same_until_told_apart() {
        let r = hand_worlds(PAIRS, 0x4a_1d, &KINGDOM_CARDS);
        println!("{r}");
        assert!(r.clean(), "{r}");
        assert!(r.pairs * 10 >= PAIRS * 9 && r.compared >= 30_000, "{r}");
        assert!(r.depth >= 40 * r.pairs, "samples taken deep enough in\n{r}");
        let other: u64 =
            r.plays.iter().filter(|((c, own), _)| !own && !info(*c).types.has(Types::TREASURE)).map(|(_, n)| n).sum();
        assert!(other >= r.pairs, "most pairs compare an Action of the other player: {other}\n{r}");
    }

    /// Few piles, so that both kinds of a Reckless pile are often in play at once: a sampled world
    /// keeps the order they were played in.
    #[test]
    fn obscheck_runs_clean_with_reckless_on_the_columns() {
        const PILES: [&str; 6] = ["Settlers", "Patrician", "Festival", "Cheap", "Reckless", "Way of the Horse"];
        let r = run(&Config { games: 150, seed: 65, agent: Agent::Uniform, turn_cap: 200, playouts: 1, pool: &PILES });
        assert_eq!((r.failures, r.panics), (0, 0), "{r}");
    }

    /// The Ruins and the Knights: what a sampled world and a replay turn up, and two worlds with the
    /// same cards still to come, whose hidden hands and decks differ.
    #[test]
    fn obscheck_runs_clean_with_the_shuffled_piles() {
        const PILES: [&str; 8] =
            ["Cultist", "Dame Anna", "Village", "Workshop", "Festival", "Cheap", "Reckless", "Way of the Horse"];
        let r = run(&Config { games: 100, seed: 71, agent: Agent::Uniform, turn_cap: 200, playouts: 1, pool: &PILES });
        assert_eq!((r.failures, r.panics), (0, 0), "{r}");
        assert_eq!((r.replays_equal, r.partial_equal), (r.replays, r.partial_replays), "{r}");
        assert!(r.replays > 0 && r.playouts > 0, "{r}");
    }

    /// Which card comes next on a shuffled pile is nobody's knowledge: worlds that differ in it alone
    /// observe the same until it is turned up.
    #[test]
    fn what_lies_under_the_top_of_a_shuffled_pile_tells_no_worlds_apart() {
        const PILES: [&str; 6] = ["Cultist", "Dame Anna", "Village", "Workshop", "Remodel", "Way of the Horse"];
        for r in [two_worlds(PAIRS, 71, &PILES), sampled_worlds(PAIRS, 71, &PILES)] {
            assert!(r.clean() && r.compared >= 20_000, "{r}");
        }
    }

    /// A short run of the observation check in a debug build. The CI check runs the release
    /// example over more games.
    #[test]
    fn obscheck_runs_clean_for_both_agents() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 12, seed: 3, agent, turn_cap: 400, playouts: 2, pool: &KINGDOM_CARDS });
            println!("{r}");
            assert_eq!((r.failures, r.panics), (0, 0), "{r}");
            assert_eq!((r.replays_equal, r.partial_equal), (r.replays, r.partial_replays), "{r}");
            assert!(r.replays > 0 && r.playouts > 0, "{r}");
            assert!(!r.failed(), "{r}");
        }
    }

    fn planted_round_trip(_: &State, _: Player, _: &Counts, _: &mut Rng) -> Result<bool, String> {
        Err("planted round trip".to_string())
    }

    fn planted_start(_: &State, _: &State, _: Player) -> Result<(), String> {
        Err("planted start".to_string())
    }

    fn planted_playout(_: State, _: &Counts, _: u64, _: u16, _: &mut Report) -> Result<(), String> {
        Err("planted playout".to_string())
    }

    fn planted_replay(_: &GameLog, _: &State) -> Result<(), String> {
        Err("planted replay".to_string())
    }

    fn panicking_round_trip(_: &State, _: Player, _: &Counts, _: &mut Rng) -> Result<bool, String> {
        panic!("planted panic")
    }

    /// `run` counts what each check it calls reports (suggestion 1): a planted failure of each
    /// ends every game as a failure that names it, a planted panic is counted as a panic, and
    /// the example's verdict (`Report::failed`) is a failure for each.
    #[test]
    fn run_reports_each_check_that_fails() {
        let cfg = Config { games: 3, seed: 7, agent: Agent::Uniform, turn_cap: 400, playouts: 1, pool: &KINGDOM_CARDS };
        let plants = [
            (Checks { round_trip: planted_round_trip, ..CHECKS }, "planted round trip"),
            (Checks { start: planted_start, ..CHECKS }, "playout start: planted start"),
            (Checks { playout: planted_playout, ..CHECKS }, "planted playout"),
            (Checks { replay: planted_replay, ..CHECKS }, "replay: planted replay"),
            (Checks { partial: planted_replay, ..CHECKS }, "replay with draws left out: planted replay"),
        ];
        for (checks, name) in plants {
            let r = run_with(&cfg, checks, 2);
            assert_eq!((r.failures, r.panics), (3, 0), "{name}\n{r}");
            assert!(r.first_failure.as_deref().is_some_and(|e| e.ends_with(name)), "{name}\n{r}");
            assert!(r.failed(), "{name}\n{r}");
        }
        let r = run_with(&cfg, Checks { round_trip: panicking_round_trip, ..CHECKS }, 2);
        assert_eq!((r.failures, r.panics), (0, 3), "{r}");
        assert!(r.first_failure.as_deref().is_some_and(|e| e.contains("planted panic")) && r.failed(), "{r}");
        assert!(!run_with(&cfg, CHECKS, 2).failed());
    }

    fn sometimes_fails_a_round_trip(_: &State, _: Player, _: &Counts, det: &mut Rng) -> Result<bool, String> {
        if det.next_u64() % 600 == 0 {
            Err("planted round trip".to_string())
        } else {
            Ok(false)
        }
    }

    /// The report of games on several threads is the report one thread builds, with the first
    /// failure of the lowest game, whatever the thread count and whether or not it divides the
    /// games (`par`).
    #[test]
    fn games_on_several_threads_report_what_one_thread_reports() {
        let cfg =
            Config { games: 23, seed: 11, agent: Agent::Greedy, turn_cap: 400, playouts: 1, pool: &KINGDOM_CARDS };
        for checks in [CHECKS, Checks { round_trip: sometimes_fails_a_round_trip, ..CHECKS }] {
            let one = run_range(&cfg, checks, 0..cfg.games);
            for threads in [1, 2, 3, 7] {
                let r = run_with(&cfg, checks, threads);
                assert_eq!(format!("{r}\n{r:?}"), format!("{one}\n{one:?}"), "{threads} threads");
            }
        }
        let failing = run_range(&cfg, Checks { round_trip: sometimes_fails_a_round_trip, ..CHECKS }, 0..cfg.games);
        assert!(failing.failures > 0 && failing.failures < cfg.games, "{failing}");
    }

    /// The tallies of every pair check on several threads are the tallies one thread builds, for
    /// a size that the thread count does not divide and one below it.
    #[test]
    fn pairs_on_several_threads_tally_what_one_thread_tallies() {
        for which in [Worlds::Two, Worlds::Sampled, Worlds::Hand, Worlds::Possessed, Worlds::Throne] {
            for pairs in [23, 2] {
                let mut one = TwoWorlds { check: which.name(), ..TwoWorlds::default() };
                which.play(0..pairs, 5, &KINGDOM_CARDS, &mut one);
                for threads in [1, 2, 3, 7] {
                    let r = worlds(which, threads, pairs, 5, &KINGDOM_CARDS);
                    assert_eq!(format!("{r}\n{r:?}"), format!("{one}\n{one:?}"), "{which:?} {pairs} {threads}");
                }
            }
        }
    }

    /// A failure in one range changes what the ranges after it tally (`step_both` stops a pair at
    /// its first choice of its own once the tally holds a failure): the sum over threads must
    /// still be the one thread's.
    #[test]
    fn a_failure_reaches_the_ranges_after_it() {
        let play = |range: Range<u64>, r: &mut TwoWorlds| {
            for i in range {
                r.pairs += 1;
                r.own_choices += u64::from(r.first_failure.is_some());
                if i == 37 || i == 80 {
                    r.first_failure.get_or_insert_with(|| format!("pair {i}"));
                }
            }
        };
        let mut one = TwoWorlds { check: "synthetic", ..TwoWorlds::default() };
        play(0..100, &mut one);
        assert_eq!((one.own_choices, one.first_failure.as_deref()), (62, Some("pair 37")));
        for threads in [1, 2, 3, 7] {
            let r = sharded("synthetic", threads, 100, play);
            assert_eq!(format!("{r:?}"), format!("{one:?}"), "{threads} threads");
        }
    }

    /// The example's two verdicts read each of their terms (suggestion 1).
    #[test]
    fn the_verdicts_read_each_term() {
        let ok = Report {
            games: 4,
            capped: 1,
            replays: 3,
            replays_equal: 3,
            partial_replays: 3,
            partial_equal: 3,
            ..Report::default()
        };
        assert!(!ok.failed());
        for bad in [
            Report { failures: 1, ..ok.clone() },
            Report { panics: 1, ..ok.clone() },
            Report { replays_equal: 2, ..ok.clone() },
            Report { partial_equal: 2, ..ok.clone() },
            Report { capped: 0, ..ok.clone() },
        ] {
            assert!(bad.failed(), "{bad:?}");
        }
        let clean = TwoWorlds { compared: 5, equal: 5, told_apart: 2, observations_differ: 2, ..TwoWorlds::default() };
        assert!(clean.clean());
        for bad in [
            TwoWorlds { first_failure: Some(String::new()), ..clean.clone() },
            TwoWorlds { equal: 4, ..clean.clone() },
            TwoWorlds { observations_differ: 1, ..clean.clone() },
            TwoWorlds { counters_differ: 1, ..clean.clone() },
        ] {
            assert!(!bad.clean(), "{bad:?}");
        }
    }

    /// `counter_differing` names each public counter on its own (suggestion 4).
    #[test]
    fn each_public_counter_is_named_when_it_alone_differs() {
        let s = crate::selfcheck::random_kingdom(&mut Rng::new(1))
            .start(Rules::default(), &mut Rng::new(2))
            .expect("setup");
        let changes: [(&str, fn(&mut State)); 7] = [
            ("turn", |t| t.turn.coins += 1),
            ("extra", |t| t.extra.dropped += 1),
            ("tokens", |t| t.tokens[1].vp += 1),
            ("pending", |t| t.pending.add(Player::P1, crate::turn::When::TurnEnd, Default::default(), None, None)),
            ("landscapes", |t| t.landscapes.mouse = Some(Slot::FIRST)),
            ("fate", |t| t.fate.boons += 1),
            ("result", |t| t.result = Some(crate::turn::score(t))),
        ];
        assert_eq!(counter_differing(&s, &s, Player::P0), None);
        for (name, change) in changes {
            let mut t = s;
            change(&mut t);
            assert_eq!(counter_differing(&s, &t, Player::P0), Some(name));
        }
    }

    /// Which card a Haven holds is no public counter for the other player, and is one for its owner. How
    /// many effects wait is public.
    #[test]
    fn the_card_a_haven_holds_is_no_public_counter_for_the_other_player() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let [a, b, both] = [&[id::GOLD][..], &[id::SILVER], &[id::GOLD, id::GOLD]].map(|held| {
            let mut g = Game::new(&["Haven"]);
            g.arrange(P0, &[id::HAVEN, id::HAVEN, id::GOLD, id::GOLD, id::SILVER], &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            for &c in held {
                g.play(id::HAVEN);
                g.play(c);
            }
            g.s
        });
        assert_eq!([P0, P1].map(|p| counter_differing(&a, &b, p)), [Some("pending"), None]);
        let more = State { pending: both.pending, ..a };
        assert_eq!(counter_differing(&a, &more, P1), Some("pending"));
    }

    /// The identity check fails on one card too many or too few of a kind, and on one hidden
    /// place too many in the other player's hand (suggestion 5).
    #[test]
    fn the_identity_check_fails_on_one_card_or_place_off() {
        let s = crate::selfcheck::random_kingdom(&mut Rng::new(3))
            .start(Rules::default(), &mut Rng::new(4))
            .expect("setup");
        let (obs, totals) = (s.observe(Player::P0), s.zones.census());
        assert_eq!(accounts_for_every_card(&s, &obs, &totals), Ok(()));
        let k = s.kinds.slots().next().expect("a kind");
        for off in [totals.with(k, totals.get(k) + 1), totals.with(k, totals.get(k) - 1)] {
            assert!(accounts_for_every_card(&s, &obs, &off).is_err());
        }
        let e = accounts_for_every_card(&s, &obs.with_hidden_hand_off_by_one(), &totals);
        assert!(e.as_ref().is_err_and(|e| e.contains("places it cannot fill")), "{e:?}");
    }

    /// A sample whose frame holds a drawn card that is not an Action of its owner's hand, which a
    /// `Fill` that skipped the field would leave (the masked slot), fails the check; a real
    /// state, and every sample of its observation for either viewer, passes it.
    #[test]
    fn a_drawn_field_that_is_no_card_of_its_types_in_its_owner_s_hand_fails_the_round_trip() {
        use crate::selfcheck::kit::{Game, P0, P1};
        struct Set(Slot);
        impl Hidden for Set {
            fn drawn(&mut self, _: Player, _: Types, card: &mut Slot) {
                *card = self.0;
            }
            fn unreached(&mut self, _what: &'static str) {}
        }
        let mut g = Game::new(&["Library", "Village", "Smithy"]);
        let hand = [id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[], &[id::VILLAGE, id::SMITHY, id::SILVER, id::ESTATE, id::GOLD], &[]);
        g.action_phase();
        let paused = (0..40)
            .map(|seed| {
                let mut w = g;
                w.rng = Capped::test(seed);
                w.play(id::LIBRARY);
                w
            })
            .find(|w| w.asks() == Some((P0, Asker::Card(id::LIBRARY), 2)))
            .expect("a seed whose draws reach an Action");
        let s = paused.s;
        assert_eq!(drawn_fields_are_cards_in_hand(&s), Ok(()));
        for viewer in [P0, P1] {
            let rt = round_trip(&s, viewer, &s.zones.census(), &mut Rng::new(7));
            assert_eq!(rt, Ok(viewer == P0), "P{}", viewer.index());
        }
        let in_hand = |c: CardId| s.count(Loc::Hand(P0), paused.slot(c)) > 0;
        let not_an_action = paused.slot(id::COPPER);
        let an_action_not_in_hand = [id::VILLAGE, id::SMITHY].into_iter().find(|&c| !in_hand(c)).expect("one left");
        for (name, card) in [("a Copper", not_an_action), ("an Action not in hand", paused.slot(an_action_not_in_hand))]
        {
            let mut bad = s;
            for f in bad.stack.as_mut_slice() {
                f.hidden(&mut Set(card));
            }
            let err = drawn_fields_are_cards_in_hand(&bad).expect_err(name);
            assert!(err.contains("a drawn card of the frame stack"), "{name}: {err}");
        }
    }

    /// The round trip checks the drawn fields of each sample, for either viewer: a sampler that
    /// deals a Copper into the drawn field fails it for P0 and for P1 (the fourth review of pull
    /// request 17, plants C1a, C1b, C6, which weakened that call with no test failing).
    #[test]
    fn the_round_trip_fails_a_sample_whose_drawn_field_is_wrong_for_either_viewer() {
        use crate::selfcheck::kit::{Game, P0, P1};
        struct Set(Slot);
        impl Hidden for Set {
            fn drawn(&mut self, _: Player, _: Types, card: &mut Slot) {
                *card = self.0;
            }
            fn unreached(&mut self, _what: &'static str) {}
        }
        let mut g = Game::new(&["Library", "Village", "Smithy"]);
        let hand = [id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::VILLAGE, id::SILVER], &[id::ESTATE, id::GOLD], &[]);
        g.action_phase();
        g.play(id::LIBRARY);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::LIBRARY), 2)));
        let copper = g.slot(id::COPPER);
        let wrong = |obs: &Observation, rng: &mut Rng| {
            let mut det = obs.determinize(rng);
            for f in det.stack.as_mut_slice() {
                f.hidden(&mut Set(copper));
            }
            det
        };
        for viewer in [P0, P1] {
            let totals = g.s.zones.census();
            assert_eq!(round_trip(&g.s, viewer, &totals, &mut Rng::new(3)), Ok(viewer == P0));
            let err = round_trip_with(&g.s, viewer, &totals, &mut Rng::new(3), wrong).expect_err("a wrong drawn field");
            assert!(err.contains("a drawn card of the frame stack"), "P{}: {err}", viewer.index());
        }
    }

    /// A sampled world in which the cards of the Reckless pile were played in another order.
    #[test]
    fn the_round_trip_fails_a_sample_with_another_order_of_play() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let world = |plays: [CardId; 2]| {
            let mut g = Game::traits(&["Settlers"], &[], &[("Reckless", "Settlers")]);
            g.arrange(P0, &plays, &[id::SILVER; 12], &[], &[]);
            g.action_phase();
            plays.iter().for_each(|&c| g.play(c));
            g.s
        };
        let [s, other] = [[id::SETTLERS, id::BUSTLING_VILLAGE], [id::BUSTLING_VILLAGE, id::SETTLERS]].map(world);
        for viewer in [P0, P1] {
            let totals = s.zones.census();
            assert_eq!(round_trip(&s, viewer, &totals, &mut Rng::new(3)), Ok(viewer == P0));
            let wrong = |_: &Observation, rng: &mut Rng| other.observe(viewer).determinize(rng);
            let err = round_trip_with(&s, viewer, &totals, &mut Rng::new(3), wrong).expect_err("another order");
            assert!(err.contains("the order of play"), "P{}: {err}", viewer.index());
        }
    }

    /// Frames that no game of the cards setup accepts holds at a decision, put below one by hand:
    /// each field declared as unreached is counted by the observation, and the round trip fails
    /// on it. A frame with no such field counts nothing.
    #[test]
    fn a_frame_field_declared_unreached_is_counted_and_fails_the_round_trip() {
        use crate::state::Marks;
        use crate::turn::{About, By, GainTo, Moved, Outcome, Source, When, Window};
        let s = crate::selfcheck::random_kingdom(&mut Rng::new(5))
            .start(Rules::default(), &mut Rng::new(6))
            .expect("setup");
        let (k, p) = (s.kinds.slots().next().expect("a kind"), Player::P1);
        let window = |when: When, about: About| EngineFrame::Window(Window::new(when, p, about));
        let unreached = [
            EngineFrame::Deliver { outcome: Outcome { moved: 1, card: Some(k), ..Outcome::default() }, shown: false },
            EngineFrame::WindowEach { when: When::Discard, player: p, card: k, n: 2, more: false },
            EngineFrame::Fire(Source::Card(k)),
            EngineFrame::Step(Step::Reveal { player: p, card: k }),
            EngineFrame::Step(Step::Trash { player: p, card: k, from: Loc::Hand(p), unheard: None }),
            EngineFrame::Step(Step::Discard { player: p, card: k, from: Loc::Hand(p) }),
            EngineFrame::Step(Step::Topdeck { player: p, card: k }),
            EngineFrame::Step(Step::RevealTopdeck { player: p, card: k }),
            EngineFrame::Step(Step::DiscardToDeck { player: p, card: k }),
            EngineFrame::Step(Step::DiscardToDeckShown { player: p, card: k, n: 1 }),
            EngineFrame::Step(Step::DiscardToHand { player: p, card: k, shown: true }),
            EngineFrame::Step(Step::SetAside { player: p, card: k }),
            EngineFrame::Step(Step::HandToTavern { player: p, card: k }),
            EngineFrame::Step(Step::PlaceKnown { player: p, card: k, at: 0, end: 2 }),
            EngineFrame::Step(Step::Play {
                owner: p,
                card: k,
                from: Loc::Hand(p),
                by: None,
                times: 1,
                repeats_last: true,
            }),
            EngineFrame::Step(Step::Inherit { player: p, card: Some(k) }),
        ];
        let counted = [
            EngineFrame::Deliver { outcome: Outcome { moved: 1, card: None, ..Outcome::default() }, shown: false },
            EngineFrame::Deliver { outcome: Outcome { moved: 1, card: Some(k), ..Outcome::default() }, shown: true },
            window(When::Gain, About::Moved(Moved { card: k, own: true, more: false, by: By::effect(p) })),
            window(When::Discard, About::Moved(Moved { card: k, own: true, more: false, by: By::effect(p) })),
            EngineFrame::WindowEach { when: When::Trash, player: p, card: k, n: 2, more: false },
            EngineFrame::Marks(Marks::NONE),
            window(When::AttackPlayed, About::Nothing),
            EngineFrame::Fire(Source::Pending(0)),
            EngineFrame::Step(Step::Draw { player: p, left: 1, kind: crate::turn::Drawing::Cards }),
            EngineFrame::Step(Step::Gain { player: p, card: k, to: GainTo::Hand, own: true, bought: false }),
            EngineFrame::Pay(k),
        ];
        let below = |f: EngineFrame| {
            let mut t = s;
            let top = t.stack.pop().expect("a decision");
            t.stack.push(Frame::Engine(f));
            t.stack.push(top);
            t
        };
        for (frames, n) in [(&unreached[..], 1), (&counted[..], 0)] {
            for &f in frames {
                let t = below(f);
                for viewer in [Player::P0, Player::P1] {
                    assert_eq!(t.observe(viewer).unreached(), n, "{f:?}");
                    let rt = round_trip(&t, viewer, &t.zones.census(), &mut Rng::new(1));
                    assert_eq!(rt.is_err(), n > 0, "{f:?}: {rt:?}");
                }
            }
        }
    }

    /// At a decision where the other player's choices hold no Stop (a Silver's window that
    /// Merchant opened), the other player's choice is one the decision offers (point b).
    #[test]
    fn the_other_player_s_choice_is_one_the_decision_offers() {
        let mut legal = Legal::EMPTY;
        legal.push(Choice::Mode(0));
        let window = Decision {
            actor: Player::P1,
            subject: Player::P1,
            kind: crate::decision::DecisionKind { asker: Asker::Turn(Phase::Treasure), step: 1 },
        };
        let mut rng = Rng::new(8);
        for agent in [Agent::Uniform, Agent::Greedy] {
            for _ in 0..64 {
                assert_eq!(other_choice(agent, window, &legal, &mut rng), Choice::Mode(0));
            }
        }
    }

    /// `read` without the acts that do not last: which are dropped, before a hand is taken together.
    fn forgotten_by_the_acts(read: &Read) -> Read {
        lasting(&forgotten_by_famine(read))
    }

    fn ev(verb: &'static str, player: Player, cards: Counts) -> Shown {
        Shown { verb, player, cards, moved: 0, at: None }
    }

    /// A shuffle in a step ends the proof of what its player showed on the way to the discard
    /// pile before it, and only that. Reads compare the cards each verb showed in any order, and
    /// the cards on their way to the discard pile only between that player's shuffles: the same
    /// discard before and after the shuffle is another read, a card revealed from the deck is
    /// not.
    #[test]
    fn a_shuffle_forgets_only_what_went_to_the_discard_pile_before_it() {
        use crate::selfcheck::kit::{P0, P1};
        let c = one(Slot::FIRST);
        let together = Shown { verb: TOGETHER, player: P0, cards: Counts::default(), moved: 2, at: None };
        let shuffle = ev(SHUFFLE, P0, Counts::default());
        let read = Read {
            answer: None,
            shown: vec![
                ev("reveal from the deck", P0, c),
                ev("discard face up", P0, c),
                ev(GROUP_SHOWN_OUT, P0, Counts::default()),
                ev(TOP, P0, c),
                together,
                ev("reveal the hand", P0, c),
                ev("discard face up", P1, c),
                shuffle,
                ev("discard face up", P0, c),
            ],
        };
        let kept = vec![
            ev(GROUP_SHOWN_OUT, P0, Counts::default()),
            ev("reveal the hand", P0, c),
            ev("discard face up", P1, c),
            shuffle,
            ev("discard face up", P0, c),
        ];
        assert_eq!(forgotten_by_the_acts(&read).shown, kept);
        let mut reordered = read.clone();
        reordered.shown[..7].reverse();
        assert_eq!(reordered, read, "reordered before the shuffle");
        let mut across = read.clone();
        let discard = across.shown.remove(1);
        across.shown.push(discard);
        assert_ne!(across, read, "a discard moved after the shuffle");
        let mut revealed_across = read.clone();
        revealed_across.shown.rotate_left(1);
        assert_eq!(revealed_across, read, "a card revealed from the deck moved after the shuffle");
        let mut across_other = read.clone();
        across_other.shown.swap(6, 7);
        assert_eq!(across_other, read, "another player's discard moved across P0's shuffle");
        reordered.shown.pop();
        assert_ne!(reordered, read);
    }

    /// The answer of a phase that plays cards is forgotten when a shuffle of the same player's
    /// discard pile follows it in the step, and only then: not after another player's shuffle,
    /// not with no shuffle, and never the answer of the Buy phase.
    #[test]
    fn a_shuffle_forgets_a_play_answer_of_the_same_player_only() {
        use crate::selfcheck::kit::{P0, P1};
        let play = |p| Some(Answer { choice: Choice::Stop, plays_of: Some(p) });
        let buy = Some(Answer { choice: Choice::Stop, plays_of: None });
        let shuffle = |p| vec![ev(SHUFFLE, p, Counts::default())];
        let read = |answer, shown| Read { answer, shown };
        assert_eq!(forgotten_by_the_acts(&read(play(P0), shuffle(P0))).answer, None);
        assert_eq!(forgotten_by_the_acts(&read(play(P0), shuffle(P1))).answer, play(P0));
        assert_eq!(forgotten_by_the_acts(&read(play(P0), vec![])).answer, play(P0));
        assert_eq!(forgotten_by_the_acts(&read(buy, shuffle(P0))).answer, buy);
    }

    /// A play's answer that the shuffle of one world forgets is forgotten in the other too.
    #[test]
    fn an_answer_forgotten_in_one_world_is_forgotten_in_both() {
        use crate::selfcheck::kit::{Game, P0};
        let g = Game::new(&["Village"]);
        let play = Some(Answer { choice: Choice::Stop, plays_of: Some(P0) });
        let shuffled = Read { answer: play, shown: vec![ev(SHUFFLE, P0, Counts::default())] };
        let not = Read { answer: play, shown: vec![] };
        for [a, b] in [[&shuffled, &not], [&not, &shuffled]] {
            assert!(read_apart(&g.s, &g.s, P0, a, b).is_ok());
        }
    }

    /// P1 follows Famine with the deck `a` in world A and `b`, the same cards, in world B; viewer P0.
    fn famine_pair(a: [CardId; 5], b: [CardId; 5]) -> ([State; 2], [Read; 2]) {
        use crate::selfcheck::kit::{Game, P0, P1};
        let world = |deck: [CardId; 5], chance: &WorldChance| {
            let mut g = Game::new(&["Werewolf", "Village", "Smithy"]);
            g.arrange(P0, &[id::WEREWOLF, id::WEREWOLF], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::ESTATE; 5], &deck, &[], &[]);
            g.set_hexes(&[id::FAMINE]);
            g.action_phase();
            g.until(P0, Phase::Night);
            let c = Choice::Card(id::WEREWOLF);
            let d = g.s.decision().expect("Night");
            let (x, _, shown, _) = world_step(&g.s, chance, c).expect("P0 plays a Werewolf");
            (x, Read { answer: public_answer(&d, c), shown })
        };
        let (ca, cb) = WorldChance::pair(P0, &mut Rng::new(5));
        let ((sa, ra), (sb, rb)) = (world(a, &ca), world(b, &cb));
        ([sa, sb], [ra, rb])
    }

    /// The cards Famine shuffled back end the proof of what was revealed, and only they: the
    /// Action it discards is still read, and so is the reveal when no shuffle follows it.
    #[test]
    fn famine_forgets_the_cards_it_shuffled_back_and_no_others() {
        use crate::selfcheck::kit::{P0, P1};
        let differs = [
            [id::COPPER, id::COPPER, id::ESTATE, id::SILVER, id::GOLD],
            [id::COPPER, id::SILVER, id::ESTATE, id::COPPER, id::GOLD],
        ];
        let ([a, b], [ra, rb]) = famine_pair(differs[0], differs[1]);
        assert_ne!(ra, rb);
        assert_eq!(a.observe(P0).deck_position(P1, 0), b.observe(P0).deck_position(P1, 0));
        assert_eq!(read_apart(&a, &b, P0, &ra, &rb), Ok(Apart::Forgotten { famine: true }));

        let ([a, b], [ra, rb]) = famine_pair(
            [id::COPPER, id::VILLAGE, id::ESTATE, id::SMITHY, id::GOLD],
            [id::COPPER, id::SMITHY, id::ESTATE, id::VILLAGE, id::GOLD],
        );
        assert_ne!(forgotten_by_the_acts(&ra), forgotten_by_the_acts(&rb), "the Action discarded is read");
        assert_eq!(read_apart(&a, &b, P0, &ra, &rb), Ok(Apart::Observed));

        let ([a, b], reads) = famine_pair(differs[0], differs[1]);
        let [ra, rb] = reads.map(|mut r| {
            r.shown.retain(|e| e.verb != SHUFFLED_BACK);
            r
        });
        assert!(read_apart(&a, &b, P0, &ra, &rb).is_err(), "a reveal with no shuffle after it");

        // A position of the shuffled deck still marked with the card revealed there.
        let ([mut a, mut b], [ra, rb]) = famine_pair(differs[0], differs[1]);
        for (w, card) in [(&mut a, id::COPPER), (&mut b, id::SILVER)] {
            let k = w.slot_of(card).expect("a card of the game");
            let deck = &mut w.zones.own[1].deck;
            deck.pool = deck.pool.with(k, deck.pool.get(k) - 1);
            deck.cells[deck.len as usize - 1] = Cell::known(k, Seen::BOTH);
        }
        assert!(read_apart(&a, &b, P0, &ra, &rb).is_err_and(|what| what.starts_with("the marks of a deck")));

        let ([_, _], [ra, _]) = famine_pair([id::VILLAGE, id::VILLAGE, id::SILVER, id::GOLD, id::GOLD], differs[0]);
        let moved = |r: &Read, verb| r.shown.iter().find(|e| e.verb == verb).map(|e| (e.cards.total(), e.moved));
        assert_eq!((moved(&ra, REVEALED), moved(&ra, SHUFFLED_BACK)), (Some((3, 0)), Some((1, 1))));
        let f = forgotten_by_the_acts(&ra);
        assert_eq!((moved(&f, REVEALED), moved(&f, SHUFFLED_BACK)), (Some((2, 3)), Some((0, 1))));
    }

    /// Pair 5373 of `hand_worlds` in `obscheck 3000 5 12000 20261995 1000` (pool 33), reduced:
    /// P0, in Debt with no coin, plays a Potion in world A and plays nothing in world B. The Buy
    /// decision then offers only Stop, Clean-up discards everything, and the draw shuffles the
    /// discard pile into the deck: what the play showed is gone, and the observations are equal.
    /// The viewer read the answer, which the shuffle makes forgotten (`forgotten`).
    fn potion_pair() -> ([State; 2], [Read; 2]) {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::with(&["Possession", "Village", "Smithy"], Rules { auto_single: true }, 17);
        g.arrange(P0, &[id::POTION, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE], &[id::ESTATE], &[], &[id::COPPER]);
        g.action_phase();
        g.set_debt(P0, 2);
        g.until(P0, Phase::Treasure);
        let s = g.s;
        let d = s.decision().expect("the Treasure decision");
        let (ca, cb) = WorldChance::pair(P1, &mut Rng::new(5));
        let (a, _, sa, _) = world_step(&s, &ca, Choice::Card(id::POTION)).expect("world A plays the Potion");
        let (b, _, sb, _) = world_step(&s, &cb, Choice::Stop).expect("world B plays nothing");
        assert_eq!(a.decision().map(|d| d.actor), Some(P1), "P0's turn ended inside the step");
        let reads = [
            Read { answer: public_answer(&d, Choice::Card(id::POTION)), shown: sa },
            Read { answer: public_answer(&d, Choice::Stop), shown: sb },
        ];
        ([a, b], reads)
    }

    #[test]
    fn a_potion_played_in_debt_and_shuffled_away_is_forgotten() {
        use crate::selfcheck::kit::P1;
        let ([a, b], [ra, rb]) = potion_pair();
        assert_ne!(ra, rb, "the viewer read the answers apart");
        assert!(ra.shown.iter().any(|e| e.verb == SHUFFLE), "the step shuffled");
        assert_eq!(read_apart(&a, &b, P1, &ra, &rb), Ok(Apart::Forgotten { famine: false }));
    }

    /// A play followed in its step by a shuffle of the same player's pile with no Clean-up
    /// between (Smithy drawing through an empty deck) is not forgotten: the card is in play, where
    /// the observations differ.
    #[test]
    fn a_play_before_a_shuffle_without_clean_up_is_kept() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::new(&["Smithy", "Village"]);
        let hand = [id::SMITHY, id::VILLAGE, id::ESTATE, id::ESTATE, id::ESTATE];
        g.arrange(P0, &hand, &[], &[], &[id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
        g.action_phase();
        let s = g.s;
        let d = s.decision().expect("the Action decision");
        let (ca, cb) = WorldChance::pair(P1, &mut Rng::new(5));
        let [(a, ra), (b, rb)] = [(&ca, id::SMITHY), (&cb, id::VILLAGE)].map(|(chance, card)| {
            let (x, _, shown, _) = world_step(&s, chance, Choice::Card(card)).expect("P0 plays");
            (x, Read { answer: public_answer(&d, Choice::Card(card)), shown })
        });
        assert_eq!(a.decision().map(|d| d.actor), Some(P0), "the step stopped inside P0's turn");
        assert!(ra.shown.iter().any(|e| e.verb == SHUFFLE), "the step shuffled");
        assert!(!ra.shown.iter().any(|e| e.verb == CLEANUP), "no Clean-up");
        assert!(forgotten_by_the_acts(&ra).shown.contains(&ev(PLAY, P0, one(g.slot(id::SMITHY)))), "the play is kept");
        assert_eq!(read_apart(&a, &b, P1, &ra, &rb), Ok(Apart::Observed));
    }

    /// A Caravan played in Debt with no coin stays in play through the Clean-up and the shuffle
    /// that end the step; in the other world P0 plays nothing. The reads agree once the shuffle
    /// is forgotten, and `visible` reads the Caravan in play apart: an observation that hid it
    /// would fail the pair.
    #[test]
    fn a_card_that_stays_in_play_through_clean_up_and_the_shuffle_is_read_apart() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::with(&["Caravan", "Village", "Smithy"], Rules { auto_single: true }, 17);
        g.arrange(
            P0,
            &[id::CARAVAN, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE],
            &[id::ESTATE],
            &[],
            &[id::COPPER],
        );
        g.action_phase();
        g.set_debt(P0, 2);
        let s = g.s;
        let d = s.decision().expect("the Action decision");
        let (ca, cb) = WorldChance::pair(P1, &mut Rng::new(5));
        let [(a, ra), (b, rb)] = [(&ca, Choice::Card(id::CARAVAN)), (&cb, Choice::Stop)].map(|(chance, c)| {
            let (x, _, shown, _) = world_step(&s, chance, c).expect("P0 answers");
            (x, Read { answer: public_answer(&d, c), shown })
        });
        assert_eq!(a.decision().map(|d| d.actor), Some(P1), "P0's turn ended inside the step");
        assert!(ra.shown.iter().any(|e| e.verb == CLEANUP), "{:?}", ra.shown);
        assert_eq!(
            forgotten_by_the_acts(&ra),
            forgotten_by_the_acts(&rb),
            "the reads agree once the shuffle is forgotten"
        );
        assert_ne!(visible(&a, P1), visible(&b, P1), "the Caravan in play");
        assert_eq!(read_apart(&a, &b, P1, &ra, &rb), Ok(Apart::Observed));
    }

    /// The two worlds of P0's step from the decision of `by` (Overlord or Band of Misfits), which
    /// plays the Supply card `x` in world A and `y` in world B, each drawing one card; viewer P1.
    /// With `debt`, P0 is in Debt with no coin, deck Estate and discard Copper (as `potion_pair`):
    /// Treasure and Buy offer only Stop, so the step runs through Clean-up, the shuffle and the
    /// start of P1's turn. Without, P0's deck holds Estates and the step stops at the Buy.
    fn supply_pair(by: CardId, [x, y]: [CardId; 2], debt: bool) -> ([State; 2], [Read; 2], [Journal; 2]) {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::with(&[info(by).name, info(x).name, info(y).name], Rules { auto_single: true }, 17);
        let hand = [by, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE];
        if debt {
            g.arrange(P0, &hand, &[id::ESTATE], &[], &[id::COPPER]);
        } else {
            g.arrange(P0, &hand, &[id::ESTATE; 3], &[], &[]);
        }
        g.action_phase();
        if debt {
            g.set_debt(P0, 2);
        }
        g.play(by);
        let s = g.s;
        let d = s.decision().expect("the decision of the card that plays from the Supply");
        assert_eq!((d.actor, d.kind.asker), (P0, Asker::Card(by)));
        let (ca, cb) = WorldChance::pair(P1, &mut Rng::new(5));
        let [(a, ra, ja), (b, rb, jb)] = [(&ca, x), (&cb, y)].map(|(chance, c)| {
            let (w, _, shown, j) = world_step(&s, chance, Choice::Card(c)).expect("the Supply card is played");
            (w, Read { answer: public_answer(&d, Choice::Card(c)), shown }, j)
        });
        let next = if debt { P1 } else { P0 };
        assert_eq!(a.decision().map(|d| d.actor), Some(next), "where the step stopped");
        ([a, b], [ra, rb], [ja, jb])
    }

    /// Where a step's read puts the turn-start marker. `turns` lists the first turn ends the step
    /// ran through, each as (the player whose Clean-up and shuffle it was, the player whose turn
    /// started after it); the step may run on into later turns. The read's Clean-up, shuffle and
    /// turn-start marks begin exactly with, in this order: Clean-up and shuffle of the first,
    /// then the turn start; and so on. A marker put at Clean-up (before the shuffle, with the
    /// Clean-up's player) fails it.
    fn assert_turn_marks(shown: &[Shown], turns: &[(Player, Player)], what: &str) {
        let marks: Vec<(&str, Player)> =
            shown.iter().filter(|e| [CLEANUP, SHUFFLE, TURN].contains(&e.verb)).map(|e| (e.verb, e.player)).collect();
        let want: Vec<(&str, Player)> =
            turns.iter().flat_map(|&(ended, started)| [(CLEANUP, ended), (SHUFFLE, ended), (TURN, started)]).collect();
        assert!(marks.starts_with(&want), "{what}: want {want:?} first, read {shown:?}");
    }

    /// A Supply card played, then the step runs into the next turn (Overlord as Village against
    /// Overlord as Merchant, and the same with Band of Misfits): the observations agree, since
    /// the turn's play counts, the observation's only trace of the play, start empty in the new
    /// turn. The reads and the logs hold the plays; the reads agree once a Supply play followed
    /// by a turn start is forgotten.
    #[test]
    fn a_supply_play_followed_by_the_next_turn_s_start_is_forgotten() {
        use crate::selfcheck::kit::{P0, P1};
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let ([a, b], [ra, rb], [ja, jb]) = supply_pair(by, [id::VILLAGE, id::MERCHANT], true);
            let supply = |c| ev(PLAY_SUPPLY, P0, one(a.slot_of(c).expect("in the kingdom")));
            assert_eq!(ra.shown[0], supply(id::VILLAGE), "{by:?}");
            assert_eq!(rb.shown[0], supply(id::MERCHANT), "{by:?}");
            assert!(ra.shown.iter().any(|e| e.verb == TURN), "{by:?}: {:?}", ra.shown);
            for r in [&ra, &rb] {
                assert_turn_marks(&r.shown, &[(P0, P1)], &format!("{by:?}, the ordinary next turn"));
            }
            assert_eq!(a.observe(P1), b.observe(P1), "{by:?}");
            let play = |c| Entry::Played { player: P0, card: c, how: crate::view::Play::Supply };
            assert_eq!(ja.seen_by(P1)[0], play(id::VILLAGE), "{by:?}");
            assert_eq!(jb.seen_by(P1)[0], play(id::MERCHANT), "{by:?}");
            assert_ne!(ra, rb, "{by:?}");
            assert_eq!(read_apart(&a, &b, P1, &ra, &rb), Ok(Apart::Forgotten { famine: false }), "{by:?}");
        }
    }

    /// Way of the Mouse with Village set aside; P0 holds a Moat and four Estates, with no card
    /// to draw and Debt that refuses every buy, and plays the Moat by the Way (world `a`: the
    /// set-aside Village is played) or by its own instructions (world `b`). Neither draws, and
    /// the step runs into P1's turn, where the extra Actions and the play counts are gone. The
    /// reads differ by the play aside alone; the observations agree, so the read forgets it
    /// after the turn's start, as it forgets a Supply play (`forgotten`).
    #[test]
    fn a_play_aside_followed_by_the_next_turn_s_start_is_forgotten() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::mouse(&["Moat"], "Village", Rules { auto_single: true }, 17);
        g.arrange(P0, &[id::MOAT, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.set_debt(P0, 2);
        g.play(id::MOAT);
        let s = g.s;
        let d = s.decision().expect("the Way choice");
        assert_eq!((d.actor, d.kind.asker, d.kind.step), (P0, Asker::Turn(Phase::Action), 2));
        let (ca, cb) = WorldChance::pair(P1, &mut Rng::new(5));
        let [(a, ra, ja), (b, rb, _)] =
            [(&ca, Choice::Card(id::WAY_OF_THE_MOUSE)), (&cb, Choice::Stop)].map(|(chance, c)| {
                let (w, _, shown, j) = world_step(&s, chance, c).expect("the Moat's play ends");
                (w, Read { answer: public_answer(&d, c), shown }, j)
            });
        let village = a.slot_of(id::VILLAGE).expect("set aside");
        assert_eq!(ra.shown[0], ev(PLAY_ASIDE, P0, one(village)));
        assert!(rb.shown.iter().all(|e| e.verb != PLAY_ASIDE), "{:?}", rb.shown);
        let aside = Entry::Played { player: P0, card: id::VILLAGE, how: crate::view::Play::Aside };
        assert_eq!(ja.seen_by(P1)[0], aside);
        assert_eq!(a.decision().map(|d| d.actor), Some(P1), "the step ran into P1's turn");
        assert_eq!(a.observe(P1), b.observe(P1));
        assert_ne!(ra, rb);
        assert_eq!(read_apart(&a, &b, P1, &ra, &rb), Ok(Apart::Forgotten { famine: false }));
    }

    /// Supply plays read at the Buy decision of the same turn (Village against Harbinger, each
    /// drawing one card): the reads keep them, and the observations differ in the turn, in its
    /// Actions and in its play counts, which hold the card played.
    #[test]
    fn a_supply_play_read_before_the_turn_ends_is_observed_through_the_play_counts() {
        use crate::selfcheck::kit::P1;
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let ([a, b], [ra, rb], _) = supply_pair(by, [id::VILLAGE, id::HARBINGER], false);
            assert_eq!(forgotten_by_the_acts(&ra), ra, "{by:?}: nothing forgotten");
            assert_ne!(forgotten_by_the_acts(&ra), forgotten_by_the_acts(&rb), "{by:?}");
            assert_eq!(visible(&a, P1), visible(&b, P1), "{by:?}: the zones look alike");
            let (mut x, mut y) = (a, b);
            assert_eq!(x.observe(P1).first_difference(&y.observe(P1)).as_deref(), Some("turn"), "{by:?}");
            x.turn.actions = y.turn.actions;
            assert_ne!(x.observe(P1), y.observe(P1), "{by:?}: the play counts differ");
            (x.turn.played, y.turn.played) = (Counts::default(), Counts::default());
            assert_eq!(x.observe(P1), y.observe(P1), "{by:?}: nothing else differs");
            assert_eq!(read_apart(&a, &b, P1, &ra, &rb), Ok(Apart::Observed), "{by:?}");
        }
    }

    /// A Supply play is forgotten only when a turn start follows it in the step: not after a
    /// Clean-up alone (a step stopped in the turn-end window still shows the turn's play
    /// counts), not when the turn start came before it.
    #[test]
    fn a_supply_play_is_forgotten_after_a_turn_start_only() {
        use crate::selfcheck::kit::{P0, P1};
        let c = one(Slot::FIRST);
        let read = |shown| Read { answer: None, shown };
        let (supply, cleanup, turn) =
            (ev(PLAY_SUPPLY, P0, c), ev(CLEANUP, P0, Counts::default()), ev(TURN, P1, Counts::default()));
        assert_eq!(forgotten_by_the_acts(&read(vec![supply, cleanup])).shown, vec![supply, cleanup]);
        assert_eq!(forgotten_by_the_acts(&read(vec![supply, cleanup, turn])).shown, vec![cleanup, turn]);
        assert_eq!(forgotten_by_the_acts(&read(vec![turn, supply])).shown, vec![turn, supply]);
    }

    /// The rule for a card put into play or played again: forgotten only after a Clean-up and
    /// then a shuffle, both of the card's player. Another player's Clean-up or shuffle forgets
    /// nothing.
    #[test]
    fn a_play_is_forgotten_after_its_own_player_s_clean_up_and_shuffle_only() {
        use crate::selfcheck::kit::{P0, P1};
        let c = one(Slot::FIRST);
        let mark = |verb, p| ev(verb, p, Counts::default());
        for verb in [PLAY, PLAY_AGAIN] {
            let play = ev(verb, P0, c);
            for (cleanup, shuffle) in [(P1, P1), (P0, P1), (P1, P0)] {
                let shown = vec![play, mark(CLEANUP, cleanup), mark(SHUFFLE, shuffle)];
                let read = Read { answer: None, shown: shown.clone() };
                assert_eq!(
                    forgotten_by_the_acts(&read).shown,
                    shown,
                    "{verb}: clean-up {cleanup:?}, shuffle {shuffle:?}"
                );
            }
            let shown = vec![play, mark(CLEANUP, P0), mark(SHUFFLE, P0)];
            assert_eq!(
                forgotten_by_the_acts(&Read { answer: None, shown }).shown,
                vec![mark(CLEANUP, P0), mark(SHUFFLE, P0)]
            );
        }
    }

    /// P0 plays a Potion in Debt with no coin, or nothing, at `g`'s Treasure decision, and the
    /// step runs through `owner`'s Clean-up and shuffle; returns the reads and the verdict for
    /// each viewer.
    fn potion_in(g: &crate::selfcheck::kit::Game, owner: Player) -> ([Read; 2], [Result<Apart, &'static str>; 2]) {
        use crate::selfcheck::kit::{P0, P1};
        let s = g.s;
        let d = s.decision().expect("the Treasure decision");
        assert_eq!(d.kind.asker, Asker::Turn(Phase::Treasure));
        let (ca, cb) = WorldChance::pair(P1, &mut Rng::new(5));
        let [(a, ra), (b, rb)] = [(&ca, Choice::Card(id::POTION)), (&cb, Choice::Stop)].map(|(chance, c)| {
            let (x, _, shown, _) = world_step(&s, chance, c).expect("the Treasure answer");
            (x, Read { answer: public_answer(&d, c), shown })
        });
        let potion = ev(PLAY, owner, one(s.slot_of(id::POTION).expect("Potion")));
        assert!(ra.shown.contains(&potion), "{:?}", ra.shown);
        let cleanup = ra.shown.iter().position(|e| e.verb == CLEANUP).expect("a Clean-up");
        assert_eq!(ra.shown[cleanup].player, owner, "whose Clean-up");
        assert!(ra.shown[cleanup..].iter().any(|e| e.verb == SHUFFLE && e.player == owner), "{:?}", ra.shown);
        assert!(!forgotten_by_the_acts(&ra).shown.contains(&potion), "the play is forgotten");
        let verdict = [P0, P1].map(|v| read_apart(&a, &b, v, &ra, &rb));
        ([ra, rb], verdict)
    }

    /// The play rule in an Outpost turn: P0's Potion played in its Outpost turn is forgotten
    /// after that turn's Clean-up, which is P0's, and P0's shuffle.
    #[test]
    fn a_play_in_an_outpost_turn_is_forgotten_after_its_clean_up_and_shuffle() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::with(&["Outpost", "Possession", "Village"], Rules { auto_single: true }, 17);
        g.arrange(P0, &[id::OUTPOST, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn().0, P0);
        assert_eq!(g.turn().1, TurnKind::Outpost);
        g.arrange(P0, &[id::POTION, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE], &[id::ESTATE], &[], &[id::COPPER]);
        g.set_debt(P0, 2);
        g.until(P0, Phase::Treasure);
        let (_, verdict) = potion_in(&g, P0);
        assert_eq!(verdict[P1.index()], Ok(Apart::Forgotten { famine: false }));
    }

    /// The play rule in a possessed turn: the possessed P1's Potion, played by P0, is forgotten
    /// after the turn's Clean-up, which is P1's (the turn's player), and P1's shuffle.
    #[test]
    fn a_play_in_a_possessed_turn_is_forgotten_after_the_possessed_player_s_clean_up_and_shuffle() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::with(&["Possession", "Outpost", "Village"], Rules { auto_single: true }, 17);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn().0, P1);
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.arrange(P1, &[id::POTION, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE], &[id::ESTATE], &[], &[id::COPPER]);
        g.set_debt(P1, 2);
        g.until(P1, Phase::Treasure);
        assert_eq!(g.s.decision().map(|d| d.actor), Some(P0), "P0 decides for P1");
        let (_, verdict) = potion_in(&g, P1);
        assert_eq!(verdict, [Ok(Apart::Forgotten { famine: false }); 2]);
    }

    /// Pair 6474 of `possessed_worlds` in `obscheck 3000 5 60000 20261222 1000 35`, reduced. P0
    /// possesses P1. In P1's possessed turn P0 ends the Action phase; with Debt and no coin the
    /// rest of the turn offers nothing, and its Clean-up draws P1's next hand under Possession:
    /// four Estates and a Curse in world A, three and two in world B (the deck held the cards the
    /// discard pile holds in the other world). P1's own turn offers nothing either, its Clean-up
    /// discards that hand, and the draw shuffles the pile into the deck before P0's turn. P0 saw
    /// the hands, but its mark on them went to the discard pile and the shuffle ended it; the
    /// observations agree and the pair is forgotten. A draw under Possession with no Clean-up of
    /// its player before the shuffle, or with another player's shuffle, is kept.
    #[test]
    fn a_hand_drawn_under_possession_then_discarded_and_shuffled_is_forgotten() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::with(&["Possession", "Village", "Smithy"], Rules { auto_single: true }, 17);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.actor()), (P1, TurnKind::Possessed, Some(P0)));
        let world = |top: [CardId; 5], discard: [CardId; 2]| {
            let mut w = g;
            w.arrange(P1, &[id::VILLAGE, id::PROVINCE, id::PROVINCE, id::PROVINCE, id::PROVINCE], &top, &[], &discard);
            w.hide_discard(P1);
            w.set_debt(P1, 2);
            w.action_phase();
            w.s
        };
        let (e, c) = (id::ESTATE, id::CURSE);
        let [s, t] = [world([e, e, e, e, c], [c, e]), world([e, e, e, c, c], [e, e])];
        assert_eq!(s.observe(P0), t.observe(P0), "P0 cannot tell the worlds apart before the step");
        let d = s.decision().expect("the possessed Action decision");
        let (ca, cb) = WorldChance::pair(P0, &mut Rng::new(5));
        let (a, _, sa, _) = world_step(&s, &ca, Choice::Stop).expect("world A ends the Action phase");
        let (b, _, sb, _) = world_step(&t, &cb, Choice::Stop).expect("world B ends the Action phase");
        assert_eq!((a.turn.player, a.turn.kind, a.decision().map(|d| d.actor)), (P0, TurnKind::Normal, Some(P0)));
        let [ra, rb] = [sa, sb].map(|shown| Read { answer: public_answer(&d, Choice::Stop), shown });
        let drawn = |r: &Read| r.shown.iter().find(|x| x.verb == DRAWN_POSSESSED).map(|x| x.cards);
        assert_ne!(drawn(&ra), drawn(&rb), "P0 saw the two hands apart");
        assert_eq!(read_apart(&a, &b, P0, &ra, &rb), Ok(Apart::Forgotten { famine: false }));
        let hand = ev(DRAWN_POSSESSED, P1, one(s.slot_of(id::ESTATE).expect("Estate")));
        let [cleanup, shuffle] = [CLEANUP, SHUFFLE].map(|verb| move |p| ev(verb, p, Counts::default()));
        let kept = |shown: Vec<Shown>| forgotten_by_the_acts(&Read { answer: None, shown }).shown.contains(&hand);
        assert!(!kept(vec![hand, cleanup(P1), shuffle(P1)]));
        assert!(kept(vec![hand, shuffle(P1)]), "no Clean-up: the hand is still the hand");
        assert!(kept(vec![hand, cleanup(P1), shuffle(P0)]), "another player's shuffle");
        assert!(kept(vec![hand, cleanup(P0), shuffle(P1)]), "another player's Clean-up");
        assert!(kept(vec![hand, shuffle(P1), cleanup(P1)]), "the shuffle before the Clean-up");
    }

    /// The turn-start marker in the two other ways a turn starts inside a step, from P0's
    /// Clean-up. Outpost: `start_turn` takes `(P0, Outpost)` from the queue, so the marker
    /// carries P0, the player whose Clean-up ran (the step may go on into the next turn).
    /// Possession: `(P1, Possessed)`, so the marker carries P1, the possessed player and
    /// `Turn::player`, not P0 who decides. The marker comes after P0's Clean-up and shuffle.
    #[test]
    fn the_turn_marker_carries_the_player_of_the_turn_that_starts_after_an_outpost_or_a_possession() {
        use crate::selfcheck::kit::{Game, P0, P1};
        for (by, started, kind) in [(id::OUTPOST, P0, "Outpost"), (id::POSSESSION, P1, "Possessed")] {
            let mut g = Game::with(&["Outpost", "Possession", "Village"], Rules { auto_single: true }, 17);
            g.arrange(P0, &[by, id::POTION, id::ESTATE, id::ESTATE, id::ESTATE], &[id::ESTATE], &[], &[id::COPPER]);
            g.action_phase();
            g.play(by);
            g.set_debt(P0, 2);
            g.until(P0, Phase::Treasure);
            let ([ra, rb], _) = potion_in(&g, P0);
            for r in [&ra, &rb] {
                assert_turn_marks(&r.shown, &[(P0, started)], kind);
            }
        }
    }

    /// Buying Inheritance is read and logged for both players: the purchase, then the Village
    /// set aside under P0's token, with nothing gained.
    #[test]
    fn the_purchase_and_the_card_under_the_token_are_read_and_logged_for_both_players() {
        use crate::selfcheck::kit::{Game, P0, P1};
        use crate::view::Verb;
        let k = crate::setup::Kingdom::from_names(&["Village"], &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER, id::ESTATE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        let village = g.slot(id::VILLAGE);
        let chance = WorldChance::pair(P1, &mut Rng::new(5)).0;
        let (_, _, shown, journal) = world_step(&g.s, &chance, Choice::Card(id::INHERITANCE)).expect("the purchase");
        let read: Vec<(&str, Player, u8)> = shown
            .iter()
            .filter(|e| matches!(e.verb, BOUGHT | INHERIT | "gain"))
            .map(|e| (e.verb, e.player, e.cards.get(village)))
            .collect();
        assert_eq!(read, vec![(BOUGHT, P0, 0), (INHERIT, P0, 1)]);
        for viewer in [P0, P1] {
            let entries = journal.seen_by(viewer);
            let bought = Entry::Bought { player: P0, event: id::INHERITANCE };
            assert_eq!(entries.iter().filter(|&e| *e == bought).count(), 1, "{viewer:?}: {entries:?}");
            let set_aside = |e: &Entry| matches!(e, Entry::Moved { player: P0, verb: Verb::Inherit, cards, .. } if *cards == vec![id::VILLAGE]);
            assert_eq!(entries.iter().filter(|e| set_aside(e)).count(), 1, "{viewer:?}: {entries:?}");
            assert!(!entries.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::Gain, .. })), "nothing gained");
        }
    }

    /// The start of a Reckless card's second time is read while it is under way (Chapel, which
    /// asks each time), and not once it is over (Smithy, which asks nothing), nor for a card
    /// with no Trait. A return to the pile is read with the card, as the log holds it.
    #[test]
    fn a_reckless_card_s_second_time_and_its_return_are_read() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let read = |pile: &str, c: CardId, choices: &[Choice]| {
            let mut g = Game::traits(&["Chapel", "Smithy"], &[], &[("Reckless", pile)]);
            g.arrange(P0, &[c, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            let (mut s, mut chance) = (g.s, WorldChance::pair(P1, &mut Rng::new(5)).0);
            let (mut verbs, mut logged) = (Vec::new(), Vec::new());
            for &x in choices {
                let (next, next_chance, shown, journal) = world_step(&s, &chance, x).expect("the choice");
                (s, chance) = (next, next_chance);
                let of = |e: &Shown| e.cards.iter().map(|(k, n)| (e.verb, s.kinds.id_of(k), n)).next();
                verbs.extend(shown.iter().filter(|e| matches!(e.verb, FOLLOW_AGAIN | RETURN)).filter_map(of));
                logged.extend(journal.seen_by(P1).into_iter().filter(|e| {
                    matches!(e, crate::view::Entry::Moved { verb: crate::view::Verb::ReturnFromPlay, .. })
                }));
            }
            (verbs, logged)
        };
        let play = |c: CardId| [card(c), Choice::Stop, Choice::Stop];
        let (again, _) = read("Chapel", id::CHAPEL, &play(id::CHAPEL));
        assert_eq!(again, vec![(FOLLOW_AGAIN, id::CHAPEL, 1)]);
        assert_eq!(read("Smithy", id::CHAPEL, &play(id::CHAPEL)[..2]).0, vec![]);
        let stops = [card(id::SMITHY), Choice::Stop, Choice::Stop];
        let (back, logged) = read("Smithy", id::SMITHY, &stops);
        assert_eq!(back, vec![(RETURN, id::SMITHY, 1)]);
        let entry = crate::view::Entry::Moved {
            player: P0,
            verb: crate::view::Verb::ReturnFromPlay,
            count: 1,
            cards: vec![id::SMITHY],
            top: None,
        };
        assert_eq!(logged, vec![entry]);
    }

    /// Reckless Chapel, to P1. World A ends the first time and is asked again; world B picks a
    /// Copper and is still in it. Nothing has moved, so the start of the second time alone tells
    /// them apart. Two worlds that both start it and differ in P0's hand alone read the same.
    #[test]
    fn the_start_of_a_second_time_alone_tells_two_worlds_apart() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let chapel = |[fourth, top]: [CardId; 2]| {
            let mut deck = [id::COPPER; 12];
            deck[0] = top;
            let mut g = Game::traits(&["Chapel", "Smithy"], &[], &[("Reckless", "Chapel")]);
            g.arrange(P0, &[id::CHAPEL, id::COPPER, id::COPPER, fourth, id::COPPER], &deck, &[], &[]);
            g.action_phase();
            g.play(id::CHAPEL);
            g.s
        };
        let s = chapel([id::COPPER, id::SILVER]);
        let d = s.decision().expect("Chapel asks");
        let choices = [Choice::Stop, card(id::COPPER)];
        assert_eq!(public_answer(&d, choices[0]), public_answer(&d, choices[1]));
        let chance = WorldChance::pair(P1, &mut Rng::new(5)).0;
        let [(a, ra), (b, rb)] = choices.map(|c| {
            let (next, _, shown, _) = world_step(&s, &chance, c).expect("the choice");
            (next, Read { answer: public_answer(&d, c), shown })
        });
        assert_eq!(visible(&a, P1), visible(&b, P1));
        let mut without = ra.clone();
        without.shown.retain(|e| e.verb != FOLLOW_AGAIN);
        assert_eq!(without, rb);
        assert_eq!(verdict(&a, &b, P1, &[ra, rb.clone()]), Ok(Some(Apart::Observed)));
        assert!(verdict(&a, &b, P1, &[without, rb]).is_err());
        let ([x, y], reads) = stepped([s, chapel([id::SILVER, id::COPPER])], P1, &[Choice::Stop], 5);
        assert!(reads[0].shown.iter().any(|e| e.verb == FOLLOW_AGAIN));
        assert_eq!(verdict(&x, &y, P1, &reads), Ok(None));
    }

    /// Each way of playing a card is read with its case, as the log holds it: Throne Room on
    /// Village (both put into play, then the Village played again), a Royal Carriage called
    /// from the Tavern mat (put into play) replaying a Village (played again), Overlord playing
    /// the Supply's Village (from the Supply), an Estate playing the Village under its player's
    /// token (aside). The read's plays and the log's are the same, in order.
    #[test]
    fn every_way_of_playing_a_card_is_read_with_its_case_as_the_log_holds_it() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        use crate::view::Play;
        let mut cases = Vec::new();
        let mut g = Game::new(&["Throne Room", "Village"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::VILLAGE, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        let throne = vec![(PLAY, id::THRONE_ROOM), (PLAY, id::VILLAGE), (PLAY_AGAIN, id::VILLAGE)];
        cases.push((g.s, vec![card(id::THRONE_ROOM), card(id::VILLAGE)], throne));
        let mut g = Game::new(&["Royal Carriage", "Village"]);
        g.arrange(P0, &[id::VILLAGE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.action_phase();
        g.play(id::VILLAGE);
        assert!(g.legal().contains(&card(id::ROYAL_CARRIAGE)), "the call is offered: {:?}", g.legal());
        cases.push((g.s, vec![card(id::ROYAL_CARRIAGE)], vec![(PLAY, id::ROYAL_CARRIAGE), (PLAY_AGAIN, id::VILLAGE)]));
        let mut g = Game::new(&["Overlord", "Village"]);
        g.arrange(P0, &[id::OVERLORD, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        cases.push((
            g.s,
            vec![card(id::OVERLORD), card(id::VILLAGE)],
            vec![(PLAY, id::OVERLORD), (PLAY_SUPPLY, id::VILLAGE)],
        ));
        // An Estate under Inheritance: put into play, then the card under the token played aside.
        let k = crate::setup::Kingdom::from_names(&["Village"], &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        let village = g.slot(id::VILLAGE);
        g.s.zones.apply(&g.s.kinds.clone(), P0, P0, Move::Inherit(village), &mut Capped::test(1));
        g.s.tokens[0].inherited = Heir::Bought(Some(village));
        g.arrange(P0, &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        cases.push((g.s, vec![card(id::ESTATE)], vec![(PLAY, id::ESTATE), (PLAY_ASIDE, id::VILLAGE)]));
        for (mut s, choices, want) in cases {
            let c = choices[0];
            let mut chance = WorldChance::pair(P1, &mut Rng::new(5)).0;
            let (mut shown, mut entries) = (Vec::new(), Vec::new());
            // A question with one answer may be answered by the rules inside the step.
            for &x in &choices {
                if x != c && !s.legal().contains(x) {
                    continue;
                }
                let (next, next_chance, more, journal) = world_step(&s, &chance, x).expect("the play");
                (s, chance) = (next, next_chance);
                shown.extend(more);
                entries.extend(journal.seen_by(P1));
            }
            let read: Vec<(&str, CardId)> = shown
                .iter()
                .filter(|e| matches!(e.verb, PLAY | PLAY_AGAIN | PLAY_SUPPLY | PLAY_ASIDE))
                .map(|e| (e.verb, s.kinds.id_of(e.cards.iter().next().expect("a card").0)))
                .collect();
            assert_eq!(read, want, "{c:?}");
            let logged: Vec<(&str, CardId)> = entries
                .into_iter()
                .filter_map(|e| match e {
                    Entry::Played { card, how: Play::Entered, .. } => Some((PLAY, card)),
                    Entry::Played { card, how: Play::Again, .. } => Some((PLAY_AGAIN, card)),
                    Entry::Played { card, how: Play::Supply, .. } => Some((PLAY_SUPPLY, card)),
                    Entry::Played { card, how: Play::Aside, .. } => Some((PLAY_ASIDE, card)),
                    _ => None,
                })
                .collect();
            assert_eq!(logged, want, "{c:?}: the log");
        }
    }

    /// Pair 580 of `two_worlds` in `obscheck 500 5 1000 1 1000 44` (pool 44), reduced: P1 trashes a
    /// Copper with Ratcatcher in the window of its turn's start. Holding a Market Square, P1 is
    /// asked about the trash; without one, about the turn's start again. Both are the same kind of
    /// question, and P0 reads which event it is about, as the observation shows it.
    #[test]
    fn the_event_a_window_asks_about_is_read() {
        use crate::selfcheck::kit::{worlds, P0, P1};
        let piles = ["Market Square", "Ratcatcher"];
        let [a, b] = worlds(&piles, id::MARKET_SQUARE, id::ESTATE, |g, x, y| {
            g.to_mat(P1, id::RATCATCHER);
            g.to_mat(P1, id::RATCATCHER);
            g.arrange(P0, &[id::COPPER; 5], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::COPPER, id::COPPER, x], &[id::COPPER, id::COPPER, y], &[], &[]);
            g.next_turn();
            g.play(id::RATCATCHER);
            g.step(Choice::Card(id::COPPER));
        });
        let start = Asker::Turn(Phase::Start);
        assert_eq!([a.asks(), b.asks()], [Some((P1, start, 1)); 2]);
        assert_ne!(a.s.observe(P0), b.s.observe(P0));
        let [x, y] = [a, b].map(|g| visible(&g.s, P0));
        let read = [&x, &y].map(|v| v.event.map(|(when, player, (waiting, _))| (when, player, waiting)));
        assert_eq!(read, [Some((When::Trash, P1, 0)), Some((When::StartOfTurn, P1, 0))]);
        assert_eq!(Visible { event: None, ..x }, Visible { event: None, ..y }, "nothing else tells them apart");
    }

    /// Pair 822 of `two_worlds` in `obscheck 1 1 12000 20262301 1000 66`, reduced: P1 calls
    /// Ratcatcher, trashes an Estate, trashes a Copper by Sewers and takes Tomb's token for the
    /// Copper. With a Market Square P1 is still asked about the Copper; without one its window is
    /// done and P1 is asked about the Estate. P0 reads which card the question is about. A window
    /// left open below that the question does not show is not read, so it stays a leak.
    #[test]
    fn the_card_a_window_asks_about_is_read_at_the_other_player_s_decision() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let piles = ["Market Square", "Ratcatcher"];
        let k = crate::setup::Kingdom::from_names(&piles, &["Sewers", "Tomb"]).expect("runs");
        let rules = Rules { auto_single: false, ..Rules::default() };
        let [a, b] = [(id::ESTATE, id::MARKET_SQUARE), (id::MARKET_SQUARE, id::ESTATE)].map(|(x, y)| {
            let mut g = Game::of(k, rules, 17);
            g.own(P1, id::SEWERS);
            g.to_mat(P1, id::RATCATCHER);
            g.arrange(P0, &[id::COPPER; 5], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::COPPER, id::ESTATE, x], &[id::COPPER, id::COPPER, y], &[], &[]);
            g.next_turn();
            for c in [id::RATCATCHER, id::ESTATE, id::SEWERS, id::COPPER, id::TOMB] {
                g.step(Choice::Card(c));
            }
            g.s
        });
        assert_eq!(a.decision(), b.decision());
        assert_ne!(a.observe(P0), b.observe(P0));
        let [x, y] = [&a, &b].map(|s| visible(s, P0));
        assert_ne!(x.event, y.event);
        assert_eq!(Visible { event: None, ..x }, Visible { event: None, ..y }, "nothing else tells them apart");

        let mut left_open = a;
        let below = crate::turn::Window::new(When::TurnEnd, P0, About::Nothing);
        left_open.stack = Default::default();
        left_open.stack.push(Frame::Engine(EngineFrame::Window(below)));
        for &f in a.stack.as_slice() {
            left_open.stack.push(f);
        }
        assert_ne!(left_open.observe(P0), a.observe(P0));
        assert_eq!(visible(&left_open, P0), visible(&a, P0), "the reading excuses no window below");
    }

    /// Pair 8779 of `hand_worlds` in `obscheck 3000 5 12000 7640204 1000 64`, reduced: P1
    /// discards one Tunnel or two. P0 saw how many cards went and the top one, not how many of
    /// them will ask.
    #[test]
    fn the_number_of_tunnels_waiting_to_be_shown_is_not_read() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let [a, b] = [(id::COPPER, id::TUNNEL), (id::TUNNEL, id::COPPER)].map(|(x, below)| {
            let mut g = Game::new(&["Militia", "Tunnel"]);
            g.ask_everything();
            g.arrange(P0, &[id::MILITIA], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::TUNNEL, x, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER, below], &[], &[]);
            g.action_phase();
            g.play(id::MILITIA);
            // Picks go in the order of the kinds, the Coppers first.
            for c in [x, id::TUNNEL] {
                g.step(Choice::Card(c));
            }
            g.s
        });
        assert_ne!(a.stack.as_slice().len(), b.stack.as_slice().len(), "a window for each Tunnel");
        let [x, y] = [a, b].map(|s| visible(&s, P0));
        let read = [&x, &y].map(|v| v.event.map(|(when, player, (waiting, _))| (when, player, waiting)));
        assert_eq!(read, [Some((When::Discard, P1, 0)); 2]);
        assert_eq!(x, y, "P0 may tell nothing apart");
        assert!(a.observe(P0) == b.observe(P0), "and the observation tells nothing apart");
    }

    /// Pair 1208 of `two_worlds` in `obscheck 500 5 3000 1 1000 44` (pool 44), reduced: P1 trashes two
    /// Coppers at once and takes Tomb's token for the first. With a Market Square P1 is asked again
    /// about the first, and one window waits; without one, about the second, and none does. P0 reads
    /// the number at P1's decision. At a decision of P0's own over the same windows it is a leak.
    #[test]
    fn the_number_of_windows_waiting_is_read_at_the_other_player_s_decision_only() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let k = crate::setup::Kingdom::from_names(&["Market Square", "Chapel"], &["Tomb"]).expect("runs");
        let rules = Rules { auto_single: false, ..Rules::default() };
        let [a, b] = [(id::MARKET_SQUARE, id::ESTATE), (id::ESTATE, id::MARKET_SQUARE)].map(|(x, y)| {
            let mut g = Game::of(k, rules, 17);
            g.next_turn();
            g.arrange(P0, &[id::COPPER; 5], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::CHAPEL, id::COPPER, id::COPPER, x], &[id::COPPER, y], &[], &[]);
            g.action_phase();
            for c in [id::CHAPEL, id::COPPER, id::COPPER] {
                g.step(Choice::Card(c));
            }
            g.step(Choice::Stop);
            g.step(Choice::Card(id::TOMB));
            g.s
        });
        assert_ne!(a.observe(P0), b.observe(P0));
        let [x, y] = [&a, &b].map(|s| visible(s, P0));
        let read = [&x, &y].map(|v| v.event.map(|(when, player, (waiting, _))| (when, player, waiting)));
        assert_eq!(read, [Some((When::Trash, P1, 1)), Some((When::Trash, P1, 0))]);
        assert_eq!(Visible { event: None, ..x }, Visible { event: None, ..y }, "nothing else tells them apart");

        let own = [a, b].map(|mut s| {
            let mut w = crate::turn::Window::new(When::Trash, P0, crate::turn::About::Nothing);
            if let Some(&Frame::Engine(EngineFrame::Window(below))) = s.stack.last() {
                w.about = below.about;
            }
            s.stack.push(Frame::Engine(EngineFrame::Window(w)));
            s
        });
        assert_eq!(visible(&own[0], P0), visible(&own[1], P0), "the reading excuses nothing");
        assert_ne!(own[0].observe(P0), own[1].observe(P0));
    }

    /// The forgotten answer excuses nothing left in a public zone: after the Potion pair, two
    /// gains leave the same cards in P0's discard pile with another card on top in each world.
    /// The observations must differ by that top; an observation that hid it would fail.
    #[test]
    fn a_forgotten_play_answer_does_not_excuse_a_public_card_the_observation_hides() {
        use crate::selfcheck::kit::{P0, P1};
        let ([mut a, mut b], [ra, rb]) = potion_pair();
        let kinds = a.kinds;
        let (copper, curse) = (a.slot_of(id::COPPER).expect("Copper"), a.slot_of(id::CURSE).expect("Curse"));
        for (w, order) in [(&mut a, [copper, curse]), (&mut b, [curse, copper])] {
            for k in order {
                w.zones.apply(&kinds, P0, P0, Move::Gain(k, GainTo::Discard), &mut Capped::test(1));
            }
        }
        assert_ne!(visible(&a, P1), visible(&b, P1), "the tops differ");
        assert_eq!(read_apart(&a, &b, P1, &ra, &rb), Ok(Apart::Observed));
    }

    /// Pair 11457 of `throne_worlds` in `obscheck 3000 5 12000 20261995 1000` (pool 33), reduced:
    /// P0, in Debt with no coin, plays Throne Room, which plays nothing in world A and a second
    /// Throne Room in world B. Treasure and Buy then offer only Stop, Clean-up discards what is in
    /// play, and the draw shuffles the discard pile into the deck: the zones end alike for P1,
    /// whose log holds world B's play. The read holds the play too (`PLAY`), so the two answers
    /// do not read the same.
    #[test]
    fn a_play_that_clean_up_takes_away_in_the_same_step_is_read() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let mut g = Game::with(&["Throne Room", "Village", "Smithy"], Rules { auto_single: true }, 17);
        let hand = [id::THRONE_ROOM, id::THRONE_ROOM, id::ESTATE, id::ESTATE, id::ESTATE];
        g.arrange(P0, &hand, &[id::ESTATE], &[], &[id::COPPER]);
        g.action_phase();
        g.set_debt(P0, 2);
        g.play(id::THRONE_ROOM);
        let s = g.s;
        let d = s.decision().expect("Throne Room's decision");
        assert_eq!((d.actor, d.kind.asker), (P0, Asker::Card(id::THRONE_ROOM)));
        let (ca, cb) = WorldChance::pair(P1, &mut Rng::new(5));
        let (a, _, sa, ja) = world_step(&s, &ca, Choice::Stop).expect("world A plays nothing");
        let throne = Choice::Card(id::THRONE_ROOM);
        let (b, _, sb, jb) = world_step(&s, &cb, throne).expect("world B plays the second Throne Room");
        assert_eq!(a.decision().map(|d| d.actor), Some(P1), "P0's turn ended inside the step");
        assert!(sb.iter().any(|e| e.verb == SHUFFLE), "the step shuffled");
        assert_eq!(visible(&a, P1), visible(&b, P1), "the zones end alike for P1");
        assert_ne!(log_of(P1, d, Choice::Stop, &ja), log_of(P1, d, throne, &jb), "P1's log holds the play");
        let (ra, rb) = (
            Read { answer: public_answer(&d, Choice::Stop), shown: sa },
            Read { answer: public_answer(&d, throne), shown: sb },
        );
        // Put into play, then played again with nothing to play: both plays are read.
        let second = one(b.slot_of(id::THRONE_ROOM).expect("in the kingdom"));
        assert!(rb.shown.contains(&ev(PLAY, P0, second)), "{:?}", rb.shown);
        assert!(rb.shown.contains(&ev(PLAY_AGAIN, P0, second)), "{:?}", rb.shown);
        assert_ne!(ra, rb, "the viewer reads the play apart");
    }

    /// Two worlds stepped alike with the choices given, as `step_both` steps them, with the
    /// chances `WorldChance::pair` draws from `seed`; the states and what the last step showed
    /// the viewer.
    fn stepped(worlds: [State; 2], viewer: Player, choices: &[Choice], seed: u64) -> ([State; 2], [Read; 2]) {
        let [mut a, mut b] = worlds;
        let (mut ca, mut cb) = WorldChance::pair(viewer, &mut Rng::new(seed));
        let mut reads = [Read::default(), Read::default()];
        for &c in choices {
            let d = a.decision().expect("a decision");
            assert_eq!(b.decision(), Some(d), "the worlds ask alike");
            let (x, xc, sa, _) = world_step(&a, &ca, c).expect("world A takes the choice");
            let (y, yc, sb, _) = world_step(&b, &cb, c).expect("world B takes the choice");
            (a, ca, b, cb) = (x, xc, y, yc);
            let answer = public_answer(&d, c);
            reads = [Read { answer, shown: sa }, Read { answer, shown: sb }];
        }
        ([a, b], reads)
    }

    /// The verdict `step_both` gives after the last step of `stepped`, the public counters left
    /// out: `None` while the viewer reads the worlds alike and they observe alike, how the pair
    /// ends once it reads them apart, or the failure.
    fn verdict(
        a: &State,
        b: &State,
        viewer: Player,
        [read_a, read_b]: &[Read; 2],
    ) -> Result<Option<Apart>, &'static str> {
        if visible(a, viewer) != visible(b, viewer) || read_a != read_b {
            read_apart(a, b, viewer, read_a, read_b).map(Some)
        } else if a.observe(viewer) == b.observe(viewer) {
            Ok(None)
        } else {
            Err("the observations differ where the viewer reads no difference")
        }
    }

    /// The leak of pair 11457 of `obscheck 3000 5 12000 20261995 1000` (pool 33), built without
    /// Debt, so that it also shows the leak was older than Debt: in world B, P0 plays a Copper
    /// from the hand and Clean-up discards it; in world A the same Copper, which P1 knew to be in
    /// the hand, is discarded from the hand by Clean-up. The worlds end alike for P1 (the Copper
    /// marked in the discard pile, the same top), and differ only in the record world B played
    /// and released, whose generation the observation copied before.
    #[test]
    fn a_record_played_and_released_in_one_world_only_leaves_no_trace() {
        use crate::selfcheck::kit::{P0, P1};
        use crate::selfcheck::Capped;
        use crate::state::{HostSet, Rules};
        let k = crate::setup::Kingdom::from_names(&["Village", "Smithy"], &[]).expect("runs");
        let mut a = k.start(Rules { auto_single: false }, &mut Capped::test(3)).expect("setup");
        let (kinds, copper) = (a.kinds, a.slot_of(id::COPPER).expect("Copper"));
        let o = &mut a.zones.own[P0.index()];
        assert!(o.hand.get(copper) > 0, "a Copper in the hand");
        o.hand_seen = o.hand_seen.with(copper, 1);
        let mut b = a;
        b.zones.enter_play(&kinds, P0, copper, Loc::Hand(P0), HostSet::EMPTY, &mut Capped::test(4)).expect("room");
        for w in [&mut a, &mut b] {
            w.zones.apply(&kinds, P0, P0, Move::Cleanup(HostSet::EMPTY), &mut Capped::test(5));
        }
        assert_ne!(a, b, "the worlds differ");
        assert_eq!(a.zones.count(Loc::InPlay(P0), copper), 0);
        assert_eq!(verdict(&a, &b, P1, &[Read::default(), Read::default()]), Ok(None));
    }

    /// The reduced game of `obscheck 3000 5 60000 20261218 1000`, pair 55057 of `two_worlds`:
    /// P0, the viewer, plays Throne Room on Bandit, and its two plays turn up P1's four deck cards
    /// two at a time and discard each pair face up. The worlds hold the same four cards in
    /// another order, so the plays split them otherwise: Copper and Curse, then Copper and
    /// Estate, against Estate and Curse, then two Coppers. The top shown after the first pair is
    /// Copper in one world and Estate in the other. The worlds end in one state, so the viewer
    /// knows the same of it in both: the observations are equal, and so is what the viewer read.
    #[test]
    fn throne_room_bandit_splitting_the_same_four_cards_otherwise_reads_the_same() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let orders = [[id::COPPER, id::CURSE, id::COPPER, id::ESTATE], [id::ESTATE, id::CURSE, id::COPPER, id::COPPER]];
        let worlds = orders.map(|top| {
            let mut g = Game::new(&["Throne Room", "Bandit"]);
            g.arrange(P1, &[], &top, &[], &[]);
            g.arrange(P0, &[id::THRONE_ROOM, id::BANDIT], &[], &[], &[]);
            g.action_phase();
            g.s
        });
        assert_ne!(worlds[0], worlds[1]);
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "the viewer cannot tell the worlds apart before");
        let ([a, b], reads) = stepped(worlds, P0, &[card(id::THRONE_ROOM), card(id::BANDIT)], 1);
        assert_eq!((a.size(Loc::Discard(P1)), b.size(Loc::Discard(P1))), (4, 4), "both pairs discarded");
        assert_eq!(a, b, "the worlds end in one state");
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(None), "the worlds read alike");
    }

    /// Found by `throne_worlds` (`obscheck 3000 5 60000 20261219 1000`, pair 788) once the
    /// tops above were no longer read. P1's deck holds three cards P1 has looked at, Estate,
    /// Estate, Copper from the top in one world and Copper, Estate, Estate in the other, and the
    /// discard pile four Coppers. P0 plays Throne Room on Bandit: the first play turns up two and
    /// discards them; the second shuffles the discard pile under the last card and turns that up
    /// with one card of the shuffled pile. Both worlds may turn up the same four cards in all,
    /// but the pair discarded before the shuffle is in the deck and the pair after it is in the
    /// discard pile, so the viewer knows the discard pile. For each of sixteen seeds of the worlds' chances the check's
    /// verdict holds: a step read alike observes alike, and one read apart observes apart or
    /// differs only in what the shuffle took (`forgotten`). Some seed's second play turns up
    /// Estate in one world and Copper in the other, which leaves the piles apart.
    #[test]
    fn a_bandit_play_after_a_shuffle_is_read_apart_from_the_play_before_it() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let orders = [[id::ESTATE, id::ESTATE, id::COPPER], [id::COPPER, id::ESTATE, id::ESTATE]];
        let worlds = orders.map(|top| {
            let mut g = Game::new(&["Throne Room", "Bandit"]);
            g.arrange(P1, &[], &top, &[], &[id::COPPER; 4]);
            g.arrange(P0, &[id::THRONE_ROOM, id::BANDIT], &[], &[], &[]);
            g.action_phase();
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "the viewer cannot tell the worlds apart before");
        let mut apart = 0;
        for seed in 0..16 {
            let ([a, b], reads) = stepped(worlds, P0, &[card(id::THRONE_ROOM), card(id::BANDIT)], seed);
            let v = verdict(&a, &b, P0, &reads);
            assert!(v.is_ok(), "seed {seed}: {v:?}");
            apart += u32::from(v == Ok(Some(Apart::Observed)));
        }
        assert!(apart > 0, "no seed left the discard piles apart");
    }

    /// Found by `throne_worlds` (`obscheck 3000 5 60000 20261236 1000`, pair 8702) once a step's
    /// reading was split at each shuffle. P0 controls P1's turn with Possession and sees P1's
    /// draws. P1's deck holds one card and the discard pile two under a Copper on top, which P0
    /// has not seen: Copper in the deck and Estate under the top in one world, Estate and Copper
    /// in the other. Library, played from five cards, draws one card at a time up to seven: the
    /// deck's card, then after a shuffle the other two, so the worlds end in one state, though one draws Copper before the shuffle and the other Estate.
    /// Drawn cards stay in the hand whatever the shuffle does, so the viewer reads them alike.
    #[test]
    fn draws_on_either_side_of_a_shuffle_into_one_hand_read_the_same() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let worlds = [(id::COPPER, id::ESTATE), (id::ESTATE, id::COPPER)].map(|(top, under)| {
            let mut g = Game::new(&["Possession", "Library"]);
            g.arrange(
                P0,
                &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &[id::COPPER; 12],
                &[],
                &[],
            );
            g.arrange(
                P1,
                &[id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &[top],
                &[],
                &[under, id::COPPER],
            );
            g.hide_discard(P1);
            g.action_phase();
            g.play(id::POSSESSION);
            g.next_turn();
            assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
            g.s
        });
        assert_ne!(worlds[0], worlds[1]);
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "the possessor cannot tell the worlds apart before");
        let ([a, b], reads) = stepped(worlds, P0, &[card(id::LIBRARY)], 1);
        assert_eq!((a.size(Loc::Deck(P1)), a.size(Loc::Discard(P1))), (0, 0), "every card drawn");
        assert_eq!(a, b, "the worlds end in one state");
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(None), "the worlds read alike");
    }

    /// The same split by the two plays of Bandit reached through Vassal, which turns up Throne
    /// Room and plays it (P0 the viewer, P1 the victim), and in a turn of P1 that P0 controls
    /// with Possession, where P1's Throne Room plays Bandit against P0 (P1 the viewer, who has
    /// not seen P0's deck). Each ends in one state, read alike.
    #[test]
    fn the_bandit_split_reads_the_same_through_vassal_and_in_a_possessed_turn() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let orders = [[id::COPPER, id::CURSE, id::COPPER, id::ESTATE], [id::ESTATE, id::CURSE, id::COPPER, id::COPPER]];
        let piles = ["Throne Room", "Bandit", "Vassal", "Possession"];
        let vassal = orders.map(|top| {
            let mut g = Game::new(&piles);
            g.arrange(P1, &[], &top, &[], &[]);
            g.arrange(P0, &[id::VASSAL, id::BANDIT], &[id::THRONE_ROOM], &[], &[]);
            g.action_phase();
            g.s
        });
        let possessed = orders.map(|top| {
            let mut g = Game::new(&piles);
            let mut p0_top = vec![id::COPPER; 5];
            p0_top.extend(top);
            g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &p0_top, &[], &[]);
            g.arrange(P1, &[id::THRONE_ROOM, id::BANDIT, id::COPPER, id::COPPER, id::COPPER], &[], &[], &[]);
            g.action_phase();
            g.play(id::POSSESSION);
            g.next_turn();
            assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
            g.s
        });
        let cases = [
            (vassal, P0, P1, vec![card(id::VASSAL), card(id::THRONE_ROOM), card(id::BANDIT)]),
            (possessed, P1, P0, vec![card(id::THRONE_ROOM), card(id::BANDIT)]),
        ];
        for (worlds, viewer, victim, choices) in cases {
            assert_ne!(worlds[0], worlds[1]);
            assert_eq!(worlds[0].observe(viewer), worlds[1].observe(viewer), "P{} cannot tell", viewer.index());
            let left = worlds[0].size(Loc::Deck(victim)) - 4;
            let ([a, b], reads) = stepped(worlds, viewer, &choices, 1);
            assert_eq!(a.size(Loc::Deck(victim)), left, "both pairs turned up");
            assert_eq!(a, b, "the worlds end in one state");
            assert_eq!(verdict(&a, &b, viewer, &reads), Ok(None), "P{} reads the worlds alike", viewer.index());
        }
    }

    /// What `step_seen` reads from the steps, card by card: a hand shown, a card shown as a
    /// Reaction, cards revealed from the deck then trashed and discarded, a card set aside and
    /// discarded, a card gained; and a hidden draw shows nothing (point c).
    #[test]
    fn the_reading_of_the_steps_holds_each_public_event_of_the_base_set() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let counts = |g: &Game, cards: &[CardId]| {
            cards.iter().fold(Counts::default(), |c, &x| {
                let k = g.slot(x);
                c.with(k, c.get(k) + 1)
            })
        };
        let verbs = |shown: &[Shown]| shown.iter().map(|e| (e.verb, e.player)).collect::<Vec<_>>();
        let mut g = Game::new(&["Bureaucrat", "Moat", "Bandit", "Library", "Workshop", "Village"]);
        g.arrange(P1, &[id::COPPER, id::COPPER, id::SILVER, id::GOLD, id::COPPER], &[id::GOLD, id::COPPER], &[], &[]);
        g.arrange(P0, &[id::BUREAUCRAT, id::BANDIT, id::VILLAGE], &[], &[], &[]);
        g.action_phase();
        let mut chance = g.rng;
        let mut s = g.s;
        let shown = step_seen(&mut s, Choice::Card(id::VILLAGE), &mut chance, Player::P0).expect("Village");
        let village = counts(&g, &[id::VILLAGE]);
        assert_eq!(shown, [ev(PLAY, P0, village), ev(LEFT_HAND, P0, village)], "the play shows, the draw nothing");
        let shown = step_seen(&mut s, Choice::Card(id::BUREAUCRAT), &mut chance, Player::P0).expect("Bureaucrat");
        let hand = counts(&g, &[id::COPPER, id::COPPER, id::SILVER, id::GOLD, id::COPPER]);
        assert!(shown.contains(&ev("reveal the hand", P1, hand)), "{shown:?}");
        assert!(verbs(&shown).contains(&("gain", P0)), "{shown:?}");
        let shown = step_seen(&mut s, Choice::Card(id::BANDIT), &mut chance, Player::P0).expect("Bandit");
        let both = counts(&g, &[id::GOLD, id::COPPER]);
        assert!(shown.contains(&ev("reveal from the deck", P1, both)), "{shown:?}");
        assert!(shown.contains(&ev("trash", P1, counts(&g, &[id::GOLD]))), "{shown:?}");
        assert!(shown.contains(&ev("discard face up", P1, counts(&g, &[id::COPPER]))), "{shown:?}");

        let mut g = Game::new(&["Militia", "Moat", "Library", "Workshop", "Village"]);
        g.arrange(P1, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[], &[]);
        g.arrange(
            P0,
            &[id::MILITIA, id::LIBRARY, id::WORKSHOP],
            &[id::VILLAGE, id::SILVER, id::SILVER, id::SILVER, id::SILVER],
            &[],
            &[],
        );
        g.s.turn.actions = 3;
        g.action_phase();
        let (mut s, mut chance) = (g.s, g.rng);
        step_seen(&mut s, Choice::Card(id::MILITIA), &mut chance, Player::P0).expect("Militia");
        let moat = g.slot(id::MOAT);
        let reveal = s.legal().as_slice()[1];
        let shown = step_seen(&mut s, reveal, &mut chance, Player::P0).expect("Moat");
        assert!(shown.contains(&ev("reveal", P1, one(moat))), "{shown:?}");
        while s.decision().is_some_and(|d| d.actor == P1) {
            step_seen(&mut s, Choice::Stop, &mut chance, Player::P0).expect("Stop");
        }
        step_seen(&mut s, Choice::Card(id::LIBRARY), &mut chance, Player::P0).expect("Library");
        let shown = step_seen(&mut s, Choice::Card(id::VILLAGE), &mut chance, Player::P0).expect("set aside");
        let village = counts(&g, &[id::VILLAGE]);
        assert!(shown.contains(&ev("set aside", P0, village)), "{shown:?}");
        assert!(shown.contains(&ev("discard face up", P0, village)), "{shown:?}");
        step_seen(&mut s, Choice::Card(id::WORKSHOP), &mut chance, Player::P0).expect("Workshop");
        let shown = step_seen(&mut s, Choice::Card(id::SILVER), &mut chance, Player::P0).expect("gain");
        let silver = counts(&g, &[id::SILVER]);
        assert_eq!(shown, [ev("gain", P0, silver), ev(TOP, P0, silver)]);

        let mut g = Game::new(&["Bureaucrat", "Moat"]);
        g.arrange(P1, &[id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::DUCHY], &[], &[], &[]);
        g.arrange(P0, &[id::BUREAUCRAT], &[], &[], &[]);
        g.action_phase();
        let (mut s, mut chance) = (g.s, g.rng);
        let mut shown = step_seen(&mut s, Choice::Card(id::BUREAUCRAT), &mut chance, Player::P0).expect("Bureaucrat");
        assert_eq!(
            s.decision().map(|d| d.actor),
            Some(P1),
            "two Victory kinds in hand: P1 chooses the one to put back"
        );
        shown.extend(step_seen(&mut s, Choice::Card(id::ESTATE), &mut chance, Player::P0).expect("put back"));
        let estate = counts(&g, &[id::ESTATE]);
        assert!(shown.contains(&ev("reveal onto the deck", P1, estate)), "{shown:?}");
        assert!(!verbs(&shown).contains(&("reveal the hand", P1)), "{shown:?}");

        let mut g = Game::new(&["Militia", "Moat"]);
        g.arrange(P1, &[id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::DUCHY], &[], &[], &[]);
        g.arrange(P0, &[id::MILITIA], &[], &[], &[]);
        g.action_phase();
        let (mut s, mut chance) = (g.s, g.rng);
        let mut shown = step_seen(&mut s, Choice::Card(id::MILITIA), &mut chance, Player::P0).expect("Militia");
        while s.decision().is_some_and(|d| d.actor == P1) {
            let pick = s.legal().as_slice()[0];
            shown.extend(step_seen(&mut s, pick, &mut chance, Player::P0).expect("P1 picks"));
        }
        let together = Shown { verb: TOGETHER, player: P1, cards: Counts::default(), moved: 2, at: None };
        assert_eq!(shown.iter().filter(|e| e.verb == TOGETHER).collect::<Vec<_>>(), [&together], "{shown:?}");
    }

    /// The verdict on two worlds of P1's cards, each `[hand, deck from the top, discard pile]`, that
    /// P0 observes alike, after P0 plays Werewolf at Night and P1 receives Bad Omens. P0 knows of the
    /// discard pile its top only, the last card named.
    fn bad_omens(worlds: [[&[CardId]; 3]; 2]) -> ([State; 2], [Read; 2], Result<Option<Apart>, &'static str>) {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let worlds = worlds.map(|[hand, deck, discard]| {
            let mut g = Game::new(&["Werewolf", "Village", "Smithy"]);
            g.arrange(P0, &[id::WEREWOLF], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, hand, deck, &[], discard);
            g.hide_discard(P1);
            g.set_hexes(&[id::BAD_OMENS]);
            g.action_phase();
            g.until(P0, Phase::Night);
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        let ([a, b], reads) = stepped(worlds, P0, &[card(id::WEREWOLF)], 5);
        let verdict = verdict(&a, &b, P0, &reads);
        ([a, b], reads, verdict)
    }

    /// Harbinger takes an Estate from P0's discard pile, the last one in world A and one of two in
    /// world B, an Estate on top of both. P1 sees the top go in A and so knows the Estate on the deck,
    /// which the reading says where it lies; in B P1 sees nothing go but one card. The only card of a
    /// pile is read the same way, and is no shuffle.
    #[test]
    fn the_top_that_went_onto_the_deck_is_read_where_it_lies() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let (c, e, g) = (id::COPPER, id::ESTATE, id::GOLD);
        let harbinger = |worlds: [(&[CardId], &[CardId]); 2]| {
            let worlds = worlds.map(|(deck, discard)| {
                let mut g = Game::new(&["Harbinger"]);
                g.arrange(P0, &[id::HARBINGER], deck, &[], discard);
                g.hide_discard(P0);
                g.action_phase();
                g.s
            });
            assert_eq!(worlds[0].observe(P1), worlds[1].observe(P1), "P1 cannot tell the worlds apart before");
            let ([a, b], reads) = stepped(worlds, P1, &[card(id::HARBINGER), card(e)], 5);
            (verdict(&a, &b, P1, &reads), reads, a.slot_of(e).expect("a card of the game"))
        };
        let ([put, left], hidden) =
            ([TOP_TO_DECK, LEFT_PILE], Shown { moved: 1, ..ev(LEFT_PILE, P0, Counts::default()) });
        let of = |r: &Read, verbs: &[&str]| -> Vec<Shown> {
            r.shown.iter().filter(|x| verbs.contains(&x.verb)).copied().collect()
        };

        let (verdict, reads, estate) = harbinger([(&[c, e], &[g, e]), (&[c, g], &[e, e])]);
        let gone = |at| vec![Shown { at: Some(at), ..ev(put, P0, one(estate)) }, ev(left, P0, one(estate))];
        assert_eq!(verdict, Ok(Some(Apart::Observed)));
        assert_eq!(reads.each_ref().map(|r| of(r, &[put, left])), [gone(1), vec![hidden]]);

        let (verdict, reads, _) = harbinger([(&[c, g], &[e]), (&[c, g], &[e])]);
        assert_eq!(verdict, Ok(None));
        assert_eq!(of(&reads[0], &[put, left, SHUFFLE]), gone(1));
    }

    fn tops(r: &Read) -> Vec<Counts> {
        r.shown.iter().filter(|e| e.verb == TOP && e.player == Player::P1).map(|e| e.cards).collect()
    }

    /// Bad Omens puts P1's deck on the discard pile, a Copper on top in one world and an Estate in the
    /// other, and takes two Coppers out, the last there are. An Estate is then on top of both: the
    /// Copper that was on top has left, and the pile's marks hold the Estate, so P0 can prove the same
    /// of both piles. A pile whose marks hold no Estate lost what P0 saw, and the pair fails.
    #[test]
    fn a_top_covered_in_the_step_is_forgotten_only_when_the_pile_s_marks_hold_it() {
        use crate::selfcheck::kit::P0;
        let (c, e, s) = (id::COPPER, id::ESTATE, id::CURSE);
        let ([a, b], reads, verdict) =
            bad_omens([[&[e, c, s], &[c, s], &[c, s, e]], [&[s, c, s], &[e, s], &[c, c, e]]]);
        assert_ne!(tops(&reads[0])[0], tops(&reads[1])[0], "the tops that passed");
        assert_eq!(verdict, Ok(Some(Apart::Forgotten { famine: false })));

        let unmarked = [a, b].map(|mut w| {
            w.zones.own[1].discard_seen = Counts::default();
            w
        });
        assert_eq!(unmarked[0].observe(P0), unmarked[1].observe(P0));
        assert!(read_apart(&unmarked[0], &unmarked[1], P0, &reads[0], &reads[1]).is_err(), "marks that lost the tops");
    }

    /// The two Coppers that leave are all the pile had, the one seen on top among them.
    #[test]
    fn a_top_that_may_have_left_the_pile_is_forgotten() {
        use crate::selfcheck::kit::P1;
        let (c, e, s) = (id::COPPER, id::ESTATE, id::CURSE);
        // World A's pile then holds three Coppers with the deck's, world B's two of its own.
        let ([a, b], reads, _) = bad_omens([[&[e, c, s], &[c, s], &[e, c, c]], [&[c, c, s], &[e, s], &[e, c, c]]]);
        let coppers = [&a, &b].map(|w| w.count(Loc::Discard(P1), w.slot_of(c).expect("Copper")));
        assert_eq!(coppers, [1, 0], "one Copper more in world A");
        let top = |k: CardId| ev(TOP, P1, one(a.slot_of(k).expect("a card of the game")));
        let left = |k: CardId| ev(LEFT_PILE, P1, one(a.slot_of(k).expect("a card of the game")));
        let hidden = Shown { moved: 1, ..ev(LEFT_PILE, P1, Counts::default()) };
        let kept = |shown: Vec<Shown>| forgotten_by_the_acts(&Read { answer: None, shown }).shown.contains(&top(c));
        let both = Counts::default().with(a.slot_of(c).expect("Copper"), 2);
        assert!(reads.iter().all(|r| r.shown.contains(&ev(LEFT_PILE, P1, both))), "the Coppers taken are read");
        assert!(!kept(vec![top(c), left(c)]));
        assert!(!kept(vec![top(c), hidden]), "a card P0 did not see leave may be the one on top");
        assert!(kept(vec![top(c), left(e)]), "another card left");
        assert!(kept(vec![left(c), top(c)]), "the top came after");
    }

    /// P1's possessed turn (P0 decides), in which P1 plays Smithy and draws three cards, then draws
    /// the next hand in its Clean-up, all in one step, and P1's own turn asks. The same eight cards
    /// come in both worlds, but the three drawn first, in the discard pile by then, differ.
    fn two_hands() -> ([State; 2], [Read; 2]) {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let (e, c, v) = (id::ESTATE, id::CURSE, id::VILLAGE);
        let mut g = Game::with(&["Possession", "Village", "Smithy"], Rules { auto_single: true }, 17);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        let worlds = [[e, e, c, e, c, c, e, v], [e, c, c, e, e, c, e, v]].map(|top| {
            let mut w = g;
            w.arrange(P1, &[id::SMITHY, id::PROVINCE], &top, &[], &[]);
            w.set_debt(P1, 2);
            w.action_phase();
            w.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        stepped(worlds, P0, &[card(id::SMITHY)], 5)
    }

    /// Pair 309 of the biased pairs around Debt (seed 3, pool 35): what P0 saw drawn is compared by
    /// where it lies, not as one sum.
    #[test]
    fn cards_drawn_under_possession_on_either_side_of_a_clean_up_are_read_apart() {
        use crate::selfcheck::kit::P0;
        let ([a, b], reads) = two_hands();
        let drawn =
            |r: &Read| r.shown.iter().filter(|e| e.verb == DRAWN_POSSESSED).map(|e| e.cards).collect::<Vec<_>>();
        let (x, y) = (drawn(&reads[0]), drawn(&reads[1]));
        assert!(x.len() == 2 && x[0] != y[0] && x[1] != y[1], "{x:?} {y:?}");
        assert!(a.slot_of(id::ESTATE).is_some_and(|k| x[0].get(k) + x[1].get(k) == y[0].get(k) + y[1].get(k)));
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Observed)));
        assert!(read_apart(&a, &a, P0, &reads[0], &reads[1]).is_err(), "an observation that kept neither");
    }

    /// Pair 201 of the biased pairs (seed 1, pool 35): the possessed turn offers nothing and passes
    /// within the step in which P0 ends its own. P0 saw the hand it started with (the log shows its
    /// Clean-up), the shuffle took it into the deck, and the pair is forgotten. With no shuffle the
    /// discard pile's marks hold it.
    #[test]
    fn the_hand_of_a_possessed_turn_that_passes_within_the_step_is_read() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let (e, c) = (id::ESTATE, id::CURSE);
        let run = |deck: &[CardId]| {
            let mut g = Game::with(&["Possession", "Village", "Smithy"], Rules { auto_single: true }, 17);
            g.arrange(P0, &[id::POSSESSION, id::ESTATE], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.play(id::POSSESSION);
            g.until(P0, Phase::Buy);
            let worlds = [[[e, e, e, c, c], [e, e, c, c, c]], [[e, e, c, c, c], [e, e, e, c, c]]].map(|[hand, pile]| {
                let mut w = g;
                w.arrange(P1, &hand, deck, &[], &pile);
                w.hide_discard(P1);
                w.set_debt(P1, 2);
                w.s
            });
            assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
            // One chance for both worlds: they shuffle the same ten cards and draw alike.
            let (chance, _) = WorldChance::pair(P0, &mut Rng::new(5));
            let step = |s: &State| {
                let d = s.decision().expect("P0's Buy decision");
                let (x, _, shown, _) = world_step(s, &chance, Choice::Stop).expect("P0 ends its turn");
                (x, Read { answer: public_answer(&d, Choice::Stop), shown })
            };
            let [(a, ra), (b, rb)] = [step(&worlds[0]), step(&worlds[1])];
            let open = |r: &Read| r.shown.iter().find(|e| e.verb == OPEN_HAND).map(|e| e.cards);
            assert!(open(&ra).is_some() && open(&ra) != open(&rb), "P0 saw the two hands");
            verdict(&a, &b, P0, &[ra, rb])
        };
        assert_eq!(run(&[]), Ok(Some(Apart::Forgotten { famine: false })));
        assert_eq!(run(&[id::VILLAGE; 5]), Ok(Some(Apart::Observed)));
    }

    /// The possessor sees the card a Haven of the possessed player holds, also when the turn passes
    /// within the step. The card comes back to the hand and goes the way of the hand: the discard
    /// pile's marks hold it, and a shuffle after the Clean-up forgets it.
    #[test]
    fn a_card_seen_waiting_is_followed_back_to_the_hand() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let (e, c) = (id::ESTATE, id::CURSE);
        let run = |deck: &[CardId]| {
            let worlds = [(e, c), (c, e)].map(|(held, other)| {
                let mut g = Game::with(&["Possession", "Haven", "Village"], Rules { auto_single: true }, 17);
                g.next_turn();
                g.arrange(P1, &[id::HAVEN, held], &[id::COPPER; 12], &[], &[]);
                g.action_phase();
                g.play(id::HAVEN);
                g.play(held);
                g.next_turn();
                g.arrange(P0, &[id::POSSESSION, id::ESTATE], &[id::COPPER; 8], &[], &[]);
                g.action_phase();
                g.play(id::POSSESSION);
                g.until(P0, Phase::Buy);
                g.arrange(P1, &[e, e, e, c, c], deck, &[], &[other, e, e, c, c]);
                g.hide_discard(P1);
                g.set_debt(P1, 2);
                g.s
            });
            assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
            let (chance, _) = WorldChance::pair(P0, &mut Rng::new(5));
            let step = |s: &State| {
                let d = s.decision().expect("P0's Buy decision");
                let (x, _, shown, _) = world_step(s, &chance, Choice::Stop).expect("P0 ends its turn");
                (x, Read { answer: public_answer(&d, Choice::Stop), shown })
            };
            let [(a, ra), (b, rb)] = [step(&worlds[0]), step(&worlds[1])];
            let looked = |r: &Read| r.shown.iter().find(|e| e.verb == LOOKED_WAITING).map(|e| e.cards);
            assert!(looked(&ra).is_some() && looked(&ra) != looked(&rb), "P0 saw the two cards");
            ([a, b], [ra, rb])
        };
        let ([a, b], reads) = run(&[]);
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Forgotten { famine: false })));
        let ([a, b], reads) = run(&[id::VILLAGE; 5]);
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Observed)));
        let unmarked = [a, b].map(|mut s| {
            s.zones.own[P1.index()].discard_seen = Counts::default();
            s
        });
        assert!(verdict(&unmarked[0], &unmarked[1], P0, &reads).is_err(), "the pile lost what P0 saw");
    }

    /// The engine's mark on a card that waits set aside is no evidence that the viewer saw it.
    #[test]
    fn a_waiting_card_only_the_marks_show_fails_the_pair() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let held = [id::ESTATE, id::CURSE];
        let worlds = held.map(|held| {
            let mut g = Game::new(&["Haven"]);
            g.next_turn();
            g.arrange(P1, &[id::HAVEN, id::ESTATE, id::CURSE], &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            g.play(id::HAVEN);
            g.play(held);
            g.s
        });
        let quiet = [Read::default(), Read::default()];
        assert_eq!(verdict(&worlds[0], &worlds[1], P0, &quiet), Ok(None), "P0 sees a card set aside, not which");
        let [a, b] = worlds.map(|mut s| {
            let w = &mut s.zones.waiting.as_mut_slice()[0];
            let (k, _) = w.card.card().expect("the card Haven holds");
            w.card = Cell::known(k, Seen::BOTH);
            s
        });
        let with = |acts: [&[Shown]; 2]| {
            let [x, y] = acts.map(|shown| Read { answer: None, shown: shown.to_vec() });
            verdict(&a, &b, P0, &[x, y])
        };
        let looked = held.map(|c| ev(LOOKED_WAITING, P1, one(a.slot_of(c).expect("a card of the game"))));
        let hand = ev("reveal the hand", P1, one(Slot::FIRST));
        assert!(with([&[], &[]]).is_err_and(|what| what.starts_with("the marks of a deck")));
        assert!(with([&[looked[0]], &[looked[0]]]).is_err(), "the act showed the same card in both worlds");
        assert!(with([&[hand], &[]]).is_err(), "another act tells the worlds apart");
        assert_eq!(with([&[looked[0]], &[looked[1]]]), Ok(Some(Apart::Observed)));
    }

    /// P1's Archive gives one of the two cards left, of which P0 knows a Copper. In world A both are
    /// Coppers, one comes back unasked, and the mark goes with it; in world B P1 is asked. A mark that
    /// is gone where no card left, and one more where a card did, come from no act.
    #[test]
    fn a_card_that_leaves_a_group_unseen_takes_a_mark_of_its_kind() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let (c, s, e) = (id::COPPER, id::SILVER, id::ESTATE);
        let worlds = [(c, s), (s, c)].map(|(held, under)| {
            let mut g = Game::with(&["Archive"], Rules { auto_single: true }, 17);
            g.next_turn();
            g.arrange(P1, &[id::ARCHIVE], &[c, held, e, under, c, c, c, c, c, c], &[], &[]);
            g.action_phase();
            g.play(id::ARCHIVE);
            g.play(e);
            g.next_turn();
            g.until(P0, Phase::Buy);
            g.s
        });
        let marked = |mut s: State, seen: Seen| {
            let copper = s.slot_of(c).expect("a card of the game");
            let waiting = s.zones.waiting.as_mut_slice();
            let w = waiting.iter_mut().find(|w| w.card.card().is_some_and(|(k, _)| k == copper)).expect("a Copper");
            w.card = Cell::known(copper, seen);
            waiting.sort_unstable();
            s
        };
        let worlds = worlds.map(|s| marked(s, Seen::BOTH));
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        let ([a, b], reads) = stepped(worlds, P0, &[Choice::Stop], 5);
        assert_eq!([&a, &b].map(|s| s.zones.waiting.as_slice().len()), [1, 2]);
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Observed)));
        let quiet = reads.clone().map(|r| Read { shown: Vec::new(), ..r });
        assert!(verdict(&a, &b, P0, &quiet).is_err());
        let (more, less) = (marked(a, Seen::BOTH), marked(b, Seen::only(P1)));
        assert!(verdict(&more, &less, P0, &reads).is_err());
    }

    /// Inn, gained, shuffles Actions of P1's discard pile into the deck, here one that each world has
    /// alone: everybody sees which, and it lies on the deck while P1 is asked for the next. A mark on
    /// the card under it comes from no act.
    #[test]
    fn a_card_shown_on_its_way_from_the_discard_pile_is_read_on_the_deck() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let held = [id::VILLAGE, id::MARKET];
        let worlds = [held, [held[1], held[0]]].map(|[held, under]| {
            let mut g = Game::new(&["Inn", "Village", "Market"]);
            g.next_turn();
            g.arrange(P1, &[], &[id::ESTATE, under], &[], &[held, id::COPPER]);
            g.hide_discard(P1);
            g.until(P1, Phase::Buy);
            g.add_coins(5);
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        let (asked, reads) = stepped(worlds, P0, &[card(id::INN)], 5);
        assert_eq!(verdict(&asked[0], &asked[1], P0, &reads), Ok(None));
        let (chance, _) = WorldChance::pair(P0, &mut Rng::new(5));
        let [(a, ra), (b, rb)] = [0, 1].map(|i| {
            let (s, _, shown, _) = world_step(&asked[i], &chance, card(held[i])).expect("P1 picks the Action");
            (s, Read { answer: None, shown })
        });
        assert_eq!(kind_name(&a.decision().expect("Inn asks again")), "Inn/1");
        let reads = [ra, rb];
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Observed)));
        let mut leaked = a;
        let deck = &mut leaked.zones.own[P1.index()].deck;
        let under = &mut deck.cells[deck.len as usize - 2];
        *under = Cell::known(under.card().expect("a card P1 put there").0, Seen::BOTH);
        assert!(verdict(&leaked, &b, P0, &reads).is_err());
    }

    /// A card shown on a deck and then put on a mat keeps its mark there, whatever the hand and the
    /// discard pile do later; one shown under it moves down.
    #[test]
    fn a_card_shown_on_the_deck_is_followed_to_the_mat() {
        let p = Player::P1;
        let at = |verb, ix| Shown { at: Some(ix), ..ev(verb, p, Counts::default()) };
        let shown = [
            at(IN_PLACE, 7),
            at(IN_PLACE, 6),
            at(TAKEN_TO_MAT, 6),
            at(TAKEN_TO_MAT, 6),
            ev(CLEANUP, p, Counts::default()),
            Shown { moved: 4, ..ev(SHUFFLE, p, Counts::default()) },
        ];
        assert_eq!(places(&shown)[..2], [Place::Rest, Place::Rest]);
        assert_eq!(places(&shown[..3])[..2], [Place::Deck(6), Place::Rest]);
    }

    /// Two worlds in which P1 holds the first card of each list and its deck the others, the top card
    /// first, after P1 plays `by`: it draws a card and shows P1 or both players what lies under it.
    /// The lists hold the same cards.
    fn deck_shown(by: CardId, cards: [[CardId; 4]; 2], viewer: Player) -> ([State; 2], [Read; 2]) {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let worlds = cards.map(|[hand, top @ ..]| {
            let mut g = Game::new(&["Sentry", "Druid", "Village"]);
            g.arrange(P0, &[id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.next_turn();
            assert_eq!(g.turn().0, P1);
            g.arrange(P1, &[by, hand], &top, &[], &[]);
            g.action_phase();
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        stepped(worlds, viewer, &[card(by)], 5)
    }

    /// P0 controls P1's turn with Possession and sees P1's draws. Will-o'-Wisp draws one card and
    /// turns up the next into the hand: Copper then Estate in one world, Estate then Copper in the
    /// other. The hand keeps both cards and their marks, not which of the two was drawn.
    #[test]
    fn a_draw_and_a_card_turned_up_into_one_possessed_hand_are_one_hand() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let worlds = [[id::COPPER, id::ESTATE], [id::ESTATE, id::COPPER]].map(|top| {
            let mut g = Game::new(&["Possession", "Druid"]);
            let c = id::COPPER;
            g.arrange(P0, &[id::POSSESSION, c, c, c, c], &[c; 12], &[], &[]);
            g.arrange(P1, &[id::WILL_O_WISP, c, c, c, c], &top, &[], &[]);
            g.action_phase();
            g.play(id::POSSESSION);
            g.next_turn();
            assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "the possessor cannot tell the worlds apart before");
        let ([a, b], reads) = stepped(worlds, P0, &[card(id::WILL_O_WISP)], 1);
        assert_eq!(a.size(Loc::Hand(P1)), 6, "both cards in the hand");
        assert_eq!(a, b, "the worlds end in one state");
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Forgotten { famine: false })));

        let mut other = reads[1].clone();
        let drawn = other.shown.iter_mut().find(|e| e.verb == DRAWN_POSSESSED).expect("a draw");
        drawn.cards = one(b.slot_of(id::CURSE).expect("a card of the game"));
        assert!(read_apart(&a, &b, P0, &reads[0], &other).is_err(), "a drawn card the hand does not hold");
    }

    /// The shape of a card that draws, shows the hand and discards its Coppers one by one, played
    /// twice by Throne Room. The second time the hand is shown tells it anew: which of its cards were
    /// there the first time no state keeps. A Copper shown and then discarded lies in the pile, and
    /// one more there tells the worlds apart unless a shuffle took it; a pile that lost its mark
    /// fails the pair, and so does a hand that lost one.
    #[test]
    fn a_hand_shown_twice_is_the_hand_shown_last_and_the_cards_discarded_since() {
        use crate::selfcheck::kit::{P0, P1};
        let ([mut s, _], _) = deck_shown(id::SENTRY, [[id::SILVER, id::COPPER, id::GOLD, id::ESTATE]; 2], P0);
        let [c, e, g] = [id::COPPER, id::ESTATE, id::GOLD].map(|card| s.slot_of(card).expect("a card of the game"));
        let sum = |ks: &[Slot]| ks.iter().fold(Counts::default(), |all, &k| all.with(k, all.get(k) + 1));
        let show = |hand: &[Slot]| ev("reveal the hand", P1, sum(hand));
        let discard = |k| [ev("discard face up", P1, one(k)), ev(LEFT_HAND, P1, one(k))];
        let shuffle = Shown { moved: 1, ..Shown::mark(SHUFFLE, P1) };
        let read = |shown: Vec<Shown>| Read { answer: None, shown };
        let play = |hand: &[Slot]| {
            let coppers = hand.iter().filter(|&&k| k == c).flat_map(|&k| discard(k));
            std::iter::once(show(hand)).chain(coppers).collect::<Vec<_>>()
        };
        let twice = |first: &[Slot], between: &[Shown], second: &[Slot]| {
            read([play(first), between.to_vec(), play(second)].concat())
        };
        s.zones.own[1].hand = sum(&[e, g]);
        s.zones.own[1].hand_seen = sum(&[e, g]);
        s.zones.own[1].discard = sum(&[c, c, c]);
        s.zones.own[1].discard_seen = sum(&[c, c, c]);
        let ends = |a: &Read, b: &Read, s: &State| read_apart(s, s, P0, a, b);
        let same = Ok(Apart::Forgotten { famine: false });

        let (a, b) = (twice(&[c, e], &[], &[c, c, e, g]), twice(&[c, c, g], &[], &[c, e, g]));
        assert_ne!(a, b);
        assert_eq!(ends(&a, &b, &s), same, "three Coppers discarded in two ways");
        let (a, b) = (twice(&[c, e], &[shuffle], &[c, e, g]), twice(&[e], &[shuffle], &[c, e, g]));
        assert_eq!(ends(&a, &b, &s), same, "a Copper that was shuffled away");
        let (a, b) = (twice(&[c, e], &[], &[e, g]), twice(&[e], &[], &[e, g]));
        assert!(ends(&a, &b, &s).is_err(), "a Copper of the first hand the pile's marks do not tell");
        let (a, b) = (twice(&[e], &[], &[e, g]), twice(&[e], &[], &[e, e]));
        assert!(ends(&a, &b, &s).is_err(), "a second hand the hand's marks do not tell");
        let (mut a, b) = (twice(&[e], &[], &[e]), twice(&[e], &[], &[e]));
        a.shown.push(ev("reveal into the hand", P1, one(e)));
        assert!(ends(&a, &b, &s).is_err(), "a card that came after the hand was shown is one more");
    }

    /// Crossroads twice in a step: the hand and two cards more. Both worlds show four Coppers, four
    /// Estates and two Curses in all, but not in the same two hands.
    #[test]
    fn two_hands_shown_in_a_step_are_compared_one_by_one() {
        use crate::selfcheck::kit::P1;
        let k: Vec<Slot> = Slot::all().take(3).collect();
        let hand = |n: [u8; 3]| {
            let cards = k.iter().zip(n).fold(Counts::default(), |all, (&k, n)| all.with(k, n));
            ev("reveal the hand", P1, cards)
        };
        let read = |shown: [Shown; 2]| Read { answer: None, shown: shown.to_vec() };
        let a = read([hand([2, 2, 0]), hand([2, 2, 2])]);
        assert_ne!(a, read([hand([1, 2, 1]), hand([3, 2, 1])]));
        assert_eq!(a, a.clone());
    }

    /// The shape of a card that turns cards up until one fits and discards the rest, played twice
    /// by Throne Room: the same three cards, split between the plays in two ways.
    #[test]
    fn cards_turned_up_and_discarded_by_two_plays_split_in_two_ways_are_forgotten() {
        use crate::selfcheck::kit::{P0, P1};
        let ([mut s, _], _) = deck_shown(id::SENTRY, [[id::SILVER, id::COPPER, id::GOLD, id::ESTATE]; 2], P0);
        let [c, e, g] = [id::COPPER, id::ESTATE, id::GOLD].map(|card| s.slot_of(card).expect("a card of the game"));
        let sum = |ks: &[Slot]| ks.iter().fold(Counts::default(), |all, &k| all.with(k, all.get(k) + 1));
        let read = |plays: [&[Slot]; 2]| {
            let shown = |verb, cards, moved| Shown { verb, player: P1, cards, moved, at: None };
            let play = |ks: &[Slot]| {
                let top = one(*ks.last().expect("a card turned up"));
                [shown(REVEALED, sum(ks), 0), shown(TOGETHER, Counts::default(), ks.len() as u16), shown(TOP, top, 0)]
            };
            Read { answer: None, shown: plays.into_iter().flat_map(play).collect() }
        };
        let (a, b) = (read([&[c], &[e, g]]), read([&[c, e], &[g]]));
        s.zones.own[1].discard = sum(&[c, e, g]);
        s.zones.own[1].discard_seen = sum(&[c, e, g]);
        assert_eq!(read_apart(&s, &s, P0, &a, &b), Ok(Apart::Forgotten { famine: false }));
        s.zones.own[1].discard_seen = sum(&[c, g]);
        assert!(read_apart(&s, &s, P0, &a, &b).is_err(), "a mark that lost a passing top");
    }

    /// Pair 91 of `hand_worlds` (`obscheck 1 1 400 241209 1000 71`), reduced. Sir Michael's victim
    /// discards from the hand, two cards of five or one of four, the one named on top, then the two
    /// shown from the deck. The card on top and one of those shown change places between the
    /// worlds: the pile, its marks and its top end alike, and only the log keeps which came from
    /// where. A card that only its owner knows, shown among the discarded, a wrong card marked as
    /// seen, and a card that has left the pile stay failures.
    #[test]
    fn a_top_and_a_card_shown_that_change_places_are_one_pile() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let (c, e, v, x) = (id::COPPER, id::ESTATE, id::PROVINCE, id::CURSE);
        // The Curse is a card of the hand that P0 does not see go.
        let world = |held: CardId, shown: CardId, coppers: usize| {
            let mut g = Game::with(&["Dame Anna"], Rules::default(), 17);
            g.arrange(P0, &[id::SIR_MICHAEL], &[c; 6], &[], &[]);
            let hand = [&[x, held][..], &vec![c; coppers]].concat();
            g.arrange(P1, &hand, &[c, shown, c, c], &[], &[]);
            g.action_phase();
            g.play(id::SIR_MICHAEL);
            let (mut s, mut chance) = (g.s, WorldChance::pair(P0, &mut Rng::new(5)).0);
            let mut read = Read::default();
            for pick in [held, x] {
                if s.decision().is_some_and(|d| d.kind.asker == Asker::Card(id::SIR_MICHAEL)) {
                    let (next, after, shown, _) = world_step(&s, &chance, card(pick)).expect("a card to discard");
                    (s, chance, read) = (next, after, Read { answer: None, shown });
                }
            }
            (s, read)
        };
        for coppers in [3, 2] {
            let [(a, read_a), (b, read_b)] = [world(e, v, coppers), world(v, e, coppers)];
            assert_eq!(a.observe(P0), b.observe(P0));
            assert_ne!(read_a, read_b);
            let taken = read_a.shown.iter().find(|e| e.verb == TOGETHER).map(|e| e.moved);
            assert_eq!(taken, Some(coppers as u16 - 1), "what Sir Michael takes from the hand");
            assert_eq!(read_apart(&a, &b, P0, &read_a, &read_b), Ok(Apart::Forgotten { famine: false }));

            let [c, e, v, x] = [c, e, v, x].map(|card| a.slot_of(card).expect("a card of the game"));
            let with = |verb, k| {
                [&read_a, &read_b]
                    .map(|r| Read { shown: [&r.shown[..], &[ev(verb, P1, one(k))]].concat(), ..r.clone() })
            };
            let [leak_a, leak_b] = with(FACE_UP, x);
            assert!(read_apart(&a, &b, P0, &leak_a, &leak_b).is_err(), "the Curse is shown and not marked");
            assert!(read_apart(&a, &b, P0, &leak_a, &read_b).is_err(), "it is shown in one world");
            let [gone_a, gone_b] = with(LEFT_PILE, c);
            assert!(read_apart(&a, &b, P0, &gone_a, &gone_b).is_err(), "a card has left the pile");

            let marked = [a, b].map(|mut s| {
                s.zones.own[1].discard_seen =
                    [c, v, v].iter().fold(Counts::default(), |all, &k| all.with(k, all.get(k) + 1));
                s
            });
            assert!(
                read_apart(&marked[0], &marked[1], P0, &read_a, &read_b).is_err(),
                "a second Province is marked, no {e:?}"
            );
        }
    }

    /// Two worlds in which P0, the viewer, plays Rabble, by the card `by` when there is one, and P1's
    /// deck starts with `tops`; the states and what the step showed P0.
    fn rabble_pair(tops: [&[CardId]; 2], by: Option<CardId>) -> ([State; 2], [Read; 2]) {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let worlds = tops.map(|top| {
            let mut g = Game::new(&["Throne Room", "King's Court", "Rabble"]);
            g.arrange(P1, &[], top, &[], &[]);
            g.arrange(P0, &[id::THRONE_ROOM, id::KINGS_COURT, id::RABBLE], &[id::COPPER; 9], &[], &[]);
            g.action_phase();
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "the viewer cannot tell the worlds apart before");
        let plays: Vec<Choice> = by.into_iter().chain([id::RABBLE]).map(card).collect();
        stepped(worlds, P0, &plays, 1)
    }

    /// Pair 10840 of `throne_worlds` (`obscheck 3000 5 12000 20261223 1000 0`), reduced. Rabble's
    /// first reveal leaves one card, which goes back in the open, and its second turns that card
    /// up again with the one the other world put back. The same cards were seen and lie in the
    /// same places; only which of the two was seen twice differs. What was discarded and how many
    /// went back is still compared.
    #[test]
    fn a_card_put_back_alone_and_turned_up_again_is_forgotten() {
        use crate::selfcheck::kit::P0;
        let (c, e, s, u) = (id::COPPER, id::ESTATE, id::SILVER, id::CURSE);
        let ([a, b], [ra, rb]) = rabble_pair([&[s, c, u, c, e], &[s, c, e, c, u]], Some(id::THRONE_ROOM));
        assert_eq!(a, b, "the worlds end in one state");
        assert_ne!(ra, rb);
        assert_eq!(read_apart(&a, &b, P0, &ra, &rb), Ok(Apart::Forgotten { famine: false }));

        let [silver, gold] = [s, id::GOLD].map(|k| b.slot_of(k).expect("a card of the game"));
        let mut other = rb.clone();
        let discard = other.shown.iter_mut().find(|e| e.verb == "discard face up").expect("a discard");
        discard.cards = discard.cards.with(silver, 0).with(gold, 1);
        assert!(read_apart(&a, &b, P0, &ra, &other).is_err(), "another card discarded");

        let (_, [two, _]) = rabble_pair([&[s, u, u, c, e]; 2], Some(id::THRONE_ROOM));
        assert_eq!(two.shown.iter().filter(|e| e.verb == PUT_BACK).count(), 4, "two of a kind, twice");
        let mut more = rb.clone();
        let end = more.shown.iter().position(|e| e.verb == PUT_BACK).expect("a card put back");
        more.shown.remove(end);
        more.shown[end].verb = GROUP_GONE;
        assert!(read_apart(&a, &b, P0, &ra, &more).is_err(), "a group that several cards left for the deck");
    }

    /// Pair 10650 of `throne_worlds` (`obscheck 3000 5 60000 171904 1000 0`, a Reckless Rabble),
    /// reduced. Cards of one kind go back in the open like one alone: the plays turn up the same five
    /// cards split otherwise, and the viewer knows the same after them. Another card discarded and a
    /// mark lost on a card put back still fail the pair.
    #[test]
    fn cards_of_one_kind_put_back_in_the_open_read_the_same() {
        use crate::selfcheck::kit::{P0, P1};
        let (c, e, g) = (id::COPPER, id::ESTATE, id::GOLD);
        let ([a, b], reads) = rabble_pair([&[e, e, c, c, e], &[e, c, c, e, e]], Some(id::KINGS_COURT));
        assert_eq!(a, b, "the worlds end in one state");
        let turned_up = |r: &Read| r.shown.iter().filter(|e| e.verb == REVEALED).map(|e| e.cards).collect::<Vec<_>>();
        assert_ne!(turned_up(&reads[0]), turned_up(&reads[1]));
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(None));

        let [copper, gold] = [c, g].map(|k| b.slot_of(k).expect("a card of the game"));
        let mut other = reads.clone();
        let discard = other[1].shown.iter_mut().find(|e| e.verb == "discard face up").expect("a discard");
        discard.cards = discard.cards.with(copper, 1).with(gold, 1);
        assert!(verdict(&a, &b, P0, &other).is_err(), "another card discarded");

        let mut lost = b;
        let deck = &mut lost.zones.own[P1.index()].deck;
        let cell = &mut deck.cells[deck.len as usize - 2];
        let (k, _) = cell.card().expect("the second card put back");
        *cell = Cell::known(k, Seen::only(P1));
        assert!(verdict(&a, &lost, P0, &reads).is_err(), "a card put back in the open lost its mark");
    }

    /// A card put back in the open that stays on the deck is known there: the observations tell
    /// two such worlds apart, and the pair fails when they lose the marks.
    #[test]
    fn a_card_put_back_alone_that_stays_on_the_deck_is_compared() {
        use crate::selfcheck::kit::{P0, P1};
        let (c, e, s, u) = (id::COPPER, id::ESTATE, id::SILVER, id::CURSE);
        let (worlds, reads) = rabble_pair([&[s, c, u, c, e], &[s, c, e, c, u]], None);
        assert_eq!(verdict(&worlds[0], &worlds[1], P0, &reads), Ok(Some(Apart::Observed)));
        let [a, b] = worlds.map(|mut w| {
            let deck = &mut w.zones.own[P1.index()].deck;
            let cell = &mut deck.cells[deck.len as usize - 1];
            let (k, _) = cell.card().expect("the card put back");
            *cell = Cell::known(k, Seen::only(P1));
            w
        });
        assert_eq!(a.observe(P0), b.observe(P0), "the marks are lost");
        assert!(verdict(&a, &b, P0, &reads).is_err());
    }

    /// Of two kinds put back the viewer reads no order, though the last leaves the group alone; a
    /// mark that shows it the top fails the pair.
    #[test]
    fn the_order_of_two_cards_put_back_is_not_read() {
        use crate::selfcheck::kit::{card, P0, P1};
        let (e, s, u) = (id::ESTATE, id::SILVER, id::CURSE);
        let (worlds, _) = rabble_pair([&[s, u, e]; 2], None);
        let (chance, _) = WorldChance::pair(P0, &mut Rng::new(1));
        let [(a, ra), (b, rb)] = [(worlds[0], e), (worlds[1], u)].map(|(w, top)| {
            let (x, _, shown, _) = world_step(&w, &chance, card(top)).expect("P1 picks the top");
            (x, Read { answer: None, shown })
        });
        let reads = [ra, rb];
        assert_ne!(a, b);
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(None));
        let [a, b] = [a, b].map(|mut w| {
            let deck = &mut w.zones.own[P1.index()].deck;
            let cell = &mut deck.cells[deck.len as usize - 1];
            let (k, _) = cell.card().expect("the card picked");
            *cell = Cell::known(k, Seen::BOTH);
            w
        });
        assert!(verdict(&a, &b, P0, &reads).is_err());
    }

    #[test]
    fn a_discard_that_was_shuffled_away_explains_a_mark_of_the_hand_and_none_of_the_deck() {
        use crate::selfcheck::kit::{P0, P1};
        let (c, e, s) = (id::COPPER, id::ESTATE, id::SILVER);
        let ([w, _], _) = deck_shown(id::SENTRY, [[s, c, c, e]; 2], P0);
        let [k, other] = [e, c].map(|card| w.slot_of(card).expect("a card of the game"));
        let read = |k| {
            let shown = |verb, cards, moved| Shown { verb, player: P1, cards, moved, at: None };
            Read { answer: None, shown: vec![shown(TOP, one(k), 0), shown(SHUFFLE, Counts::default(), 12)] }
        };
        let (mut a, mut b) = (w, w);
        a.zones.own[1].hand_seen = one(k);
        b.zones.own[1].hand_seen = Counts::default();
        assert_ne!(a.observe(P0), b.observe(P0));
        assert_eq!(read_apart(&a, &b, P0, &read(other), &read(k)), Ok(Apart::Observed));

        let (mut a, b) = (w, w);
        let deck = &mut a.zones.own[1].deck;
        let cell = &mut deck.cells[deck.len as usize - 1];
        let (top, _) = cell.card().expect("a card P1 looked at");
        *cell = Cell::known(top, Seen::BOTH);
        assert!(read_apart(&a, &b, P0, &read(other), &read(k)).is_err());
    }

    /// A deck position's mark is no evidence of itself: P1 looks at two cards with Sentry, and a
    /// mark that shows them to P0 as well fails the pair, though it makes the observations differ.
    /// So does a mark on the card under the one that Will-o'-Wisp reveals. P1, who looked, and P0,
    /// for the card revealed, may tell.
    #[test]
    fn a_deck_card_only_the_marks_show_fails_the_pair() {
        use crate::selfcheck::kit::{P0, P1};
        let (c, e, g, s) = (id::COPPER, id::ESTATE, id::GOLD, id::SILVER);
        let marked = |worlds: [State; 2], n: usize| {
            worlds.map(|mut w| {
                let deck = &mut w.zones.own[1].deck;
                let len = deck.len as usize;
                for cell in &mut deck.cells[len - n..len] {
                    let (k, _) = cell.card().expect("a card P1 put there");
                    *cell = Cell::known(k, Seen::BOTH);
                }
                w
            })
        };
        let looks = [[s, c, g, e], [g, c, s, e]];
        let ([a, b], reads) = deck_shown(id::SENTRY, looks, P0);
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(None));
        let [x, y] = marked([a, b], 2);
        assert_ne!(x.observe(P0), y.observe(P0));
        assert!(verdict(&x, &y, P0, &reads).is_err_and(|what| what.starts_with("the marks of a deck")));
        // Also when something else of the step tells the worlds apart, unless the deck was shuffled.
        let hand = ev("reveal the hand", P1, one(Slot::FIRST));
        let with = |acts: &[Shown]| {
            let mut told = reads.clone();
            told[0].shown.extend(acts);
            read_apart(&x, &y, P0, &told[0], &told[1])
        };
        assert!(with(&[hand]).is_err());
        assert_eq!(with(&[hand, ev(SHUFFLE, P1, Counts::default())]), Ok(Apart::Observed));
        assert_eq!(with(&[hand, Shown { at: Some(0), ..ev(PUT_ON_DECK, P1, Counts::default()) }]), Ok(Apart::Observed));

        let under = [[s, c, g, e], [e, c, g, s]];
        let ([a, b], reads) = deck_shown(id::WILL_O_WISP, under, P0);
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(None), "only the top was revealed");
        let [x, y] = marked([a, b], 2);
        assert!(verdict(&x, &y, P0, &reads).is_err());

        let ([a, b], reads) = deck_shown(id::WILL_O_WISP, looks, P0);
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Observed)));
        let ([a, b], reads) = deck_shown(id::SENTRY, looks, P1);
        assert_eq!(verdict(&a, &b, P1, &reads), Ok(Some(Apart::Observed)));
        // What a card may show is written in `REVEALS_IN_PLACE`, whatever its step asks for.
        let shows = |by| {
            shown_in_the_deck(Step::RevealInPlace { player: P1, n: 2 }, Some(by), &a, &a, P0)
                .iter()
                .map(|e| e.at)
                .collect()
        };
        let at: [Vec<Option<u16>>; 3] = [shows(id::SENTRY), shows(id::WILL_O_WISP), shows(id::CHARIOT_RACE)];
        assert_eq!(at, [vec![], vec![Some(1)], vec![Some(1)]]);
    }

    /// The Sun's Gift discards one of the four cards looked at from under a top everybody knows: the
    /// mark moves down with its card, and the other world, which discards nothing, keeps it above.
    #[test]
    fn a_known_top_moves_down_when_a_card_under_it_is_discarded() {
        use crate::selfcheck::kit::P1;
        let known = |k: usize, seen| Cell::known(Slot::new(k).expect("a slot"), seen);
        let deck = |cells: &[Cell]| {
            let mut d = Deck { cells: [Cell::UNKNOWN; DECK_CAP], len: cells.len() as u16, pool: Counts::default() };
            d.cells[..cells.len()].copy_from_slice(cells);
            d
        };
        let own = |k| known(k, crate::zones::Seen::only(P1));
        let top = known(0, Seen::BOTH);
        let before = deck(&[Cell::UNKNOWN, own(0), own(1), own(2), top]);
        assert_eq!(left_the_deck(&before, &deck(&[Cell::UNKNOWN, own(0), own(2), top])), [2]);
        assert_eq!(left_the_deck(&before, &deck(&[Cell::UNKNOWN, own(1), top])), [3, 1]);
        assert_eq!(left_the_deck(&before, &deck(&[Cell::UNKNOWN, own(0), own(1), own(2)])), [4]);
        assert_eq!(left_the_deck(&before, &before), [0; 0]);

        let world = |cells: &[Cell]| {
            let mut s = crate::selfcheck::kit::Game::new(&["Village"]).s;
            s.zones.own[1].deck = deck(cells);
            s
        };
        let worlds =
            [world(&[Cell::UNKNOWN, own(0), own(2), top]), world(&[Cell::UNKNOWN, own(0), own(1), own(2), top])];
        let read = |shown: &[Shown]| Read { answer: None, shown: shown.to_vec() };
        let left = |at| read(&[Shown { at: Some(at), ..ev(TAKEN, P1, Counts::default()) }]);
        let viewer = crate::selfcheck::kit::P0;
        assert!(!marked_unshown([&worlds[0], &worlds[1]], viewer, [&left(2), &read(&[])]));
        assert!(marked_unshown([&worlds[0], &worlds[1]], viewer, [&left(4), &read(&[])]), "had the top left");
    }

    /// Two cards revealed one after the other, the first drawn in between (Throne Room on a card
    /// that draws, then reveals): which of them is in the hand and which on the deck is read. When
    /// both have been drawn their order is not.
    #[test]
    fn a_card_revealed_on_the_deck_is_read_where_it_lies() {
        use crate::selfcheck::kit::{P0, P1};
        let [x, y] = [0, 1].map(|i| one(Slot::new(i).expect("a slot")));
        let shown = |cards, at| Shown { at: Some(at), ..ev(IN_PLACE, P1, cards) };
        let taken = |p, at| Shown { at: Some(at), ..ev(TAKEN, p, Counts::default()) };
        let read = |shown| Read { answer: None, shown };
        let two = |a, b, then: &[Shown]| read([&[shown(a, 4), taken(P1, 4), shown(b, 3)], then].concat());
        assert_ne!(two(x, y, &[]), two(y, x, &[]));
        assert_eq!(two(x, y, &[taken(P1, 3)]), two(y, x, &[taken(P1, 3)]));
        assert_ne!(two(x, y, &[taken(P0, 3)]), two(y, x, &[taken(P0, 3)]), "another player's deck");
        let shuffle = Shown { moved: 6, ..ev(SHUFFLE, P1, Counts::default()) };
        assert_eq!(places(&[shown(x, 2), shuffle])[0], Place::Deck(8), "the pile went beneath");
        assert_eq!(places(&[shown(x, 2), taken(P1, 3)])[0], Place::Deck(2), "a card above it was taken");
        assert_eq!(places(&[shown(x, 2), taken(P1, 1)])[0], Place::Deck(1), "a card below it was taken");
        assert_eq!(places(&[shown(x, 2), taken(P1, 2)])[0], Place::Hand, "the card itself was drawn");
        let openly = Shown { verb: TAKEN_OPENLY, ..taken(P1, 2) };
        assert_eq!(places(&[shown(x, 2), openly])[0], Place::Nowhere, "the act that took it shows it");
        assert_eq!(places(&[shown(x, 2), shown(x, 2)]), [Place::Nowhere, Place::Deck(2)], "one card shown twice");
        assert_eq!(places(&[shown(x, 2), shown(y, 2)]), [Place::Deck(2); 2], "a card that came there unseen");
    }

    /// Throne Room on Seer, pair 9353 of `obscheck 3000 5 12000 20262216 1000 56`: the two plays show
    /// the same cards split in two ways, one Copper by both plays in world A and by one in B. P0 knows
    /// the same of both worlds in the end. A mark that the second showing lost fails the pair.
    #[test]
    fn a_card_two_plays_show_where_it_lies_is_one_card() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let (c, e, s) = (id::COPPER, id::ESTATE, id::SILVER);
        let worlds = [[c, e, c, c, s, c], [c, c, s, e, c, c]].map(|top| {
            let mut g = Game::new(&["Seer", "Throne Room", "Village"]);
            g.arrange(P0, &[c], &[c; 5], &[], &[]);
            g.next_turn();
            g.arrange(P1, &[id::THRONE_ROOM, id::SEER, id::VILLAGE], &top, &[], &[]);
            g.action_phase();
            g.s
        });
        let ([a, b], reads) = stepped(worlds, P0, &[card(id::THRONE_ROOM), card(id::SEER)], 5);
        assert_eq!(a, b, "the worlds end in one state");
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Forgotten { famine: false })));

        let mut lost = a;
        let deck = &mut lost.zones.own[P1.index()].deck;
        let top = deck.len as usize - 1;
        let (copper, _) = deck.cells[top].card().expect("a known card");
        deck.cells[top] = Cell::known(copper, Seen::only(P1));
        assert!(verdict(&lost, &b, P0, &reads).is_err(), "the second showing left no mark");
    }

    /// The card Sage takes leaves the open group for the hand in sight of both players, so the group
    /// is shown out, also when that card was the only one turned up.
    #[test]
    fn a_card_taken_from_the_open_group_to_the_hand_is_shown_there() {
        use crate::selfcheck::kit::*;
        for passed in [&[][..], &[id::COPPER, id::ESTATE]] {
            let mut g = Game::new(&["Sage"]);
            g.arrange(P0, &[id::SAGE, id::CURSE], &[passed, &[id::GOLD, id::COPPER]].concat(), &[], &[]);
            g.action_phase();
            let shown = step_seen(&mut g.s, card(id::SAGE), &mut g.rng, P1).expect("legal");
            let of = |verb: &str| shown.iter().filter(|e| e.verb == verb).count();
            assert_eq!((of(REVEALED), of("reveal into the hand")), (passed.len() + 1, 1));
            assert_eq!((of(GROUP_SHOWN_OUT), of(GROUP_GONE)), (1, 0), "{shown:?}");
        }
    }

    /// Cards turned up one by one into the open group until one goes to the hand, twice (Sage under
    /// Throne Room), with a shuffle in one play or the other: the cards passed over are in the
    /// discard pile at the end and known there, whichever play passed each. A card in the open
    /// group is not shuffled, and one that left it unshown is read where it went.
    #[test]
    fn cards_passed_over_by_two_plays_are_read_where_they_end() {
        use crate::selfcheck::kit::P1;
        let [x, y, h] = [0, 1, 2].map(|i| one(Slot::new(i).expect("a slot")));
        let none = Counts::default();
        let mark = |verb, at| Shown { at: Some(at), ..ev(verb, P1, none) };
        let show = |c, at| Shown { at: Some(at), ..ev(IN_PLACE, P1, c) };
        let pass = |c, at| vec![show(c, at), ev(REVEALED, P1, c), mark(TAKEN_OPENLY, at)];
        let hit = |at| vec![show(h, at), ev("reveal into the hand", P1, h), mark(TAKEN_OPENLY, at)];
        let out = |c| vec![ev("discard face up", P1, c), ev(GROUP_SHOWN_OUT, P1, none)];
        let shuffle = || vec![Shown { moved: 3, ..ev(SHUFFLE, P1, none) }];
        let read = |acts: &[Vec<Shown>]| forgotten_by_the_acts(&Read { answer: None, shown: acts.concat() });
        let before = [pass(x, 0), shuffle(), pass(y, 2), hit(1), out(x.with(Slot::new(1).expect("a slot"), 1))];
        let after = [pass(y, 0), shuffle(), pass(x, 2), hit(1), out(x.with(Slot::new(1).expect("a slot"), 1))];
        assert_eq!(read(&before), read(&after), "which of the two was passed before the shuffle");
        let other = [pass(x, 0), shuffle(), pass(x, 2), hit(1), out(x)];
        assert_ne!(read(&before), read(&other), "another card passed over");

        // Both plays before the shuffle, or the first one's cards shuffled and turned up again.
        let s = crate::selfcheck::kit::Game::new(&["Village"]).s;
        let once = Read { answer: None, shown: [hit(3), pass(x, 2), pass(y, 1), out(x), out(y)].concat() };
        let again = [pass(x, 2), hit(1), out(x), shuffle(), pass(y, 1), pass(x, 0), out(x), out(y)].concat();
        let again = Read { answer: None, shown: again };
        assert_ne!(once, again);
        assert_eq!(forgotten(&once, &s, P1), forgotten(&again, &s, P1), "a shuffle that left nothing in the deck");

        let group = |then: &[Shown]| places(&[&[ev(REVEALED, P1, x)], then].concat())[0];
        assert_eq!(group(&shuffle()), Place::TurnedUp);
        let gone = ev(GROUP_GONE, P1, none);
        assert_eq!(group(&[gone]), Place::Discard);
        assert_eq!(group(&[gone, shuffle()[0]]), Place::Nowhere);
    }

    /// A public discard that a shuffle of the step takes away still explains which known card stayed
    /// on the deck. P0 knows P1's top card, and P1 plays Lookout twice (Throne Room): after one
    /// trash it discards the card under the known one in world A and the known one in world B,
    /// and the second play shuffles. A mark that no lost card stands against is not explained.
    #[test]
    fn a_discard_from_the_deck_that_was_shuffled_away_explains_the_card_that_stayed() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let (k, c, s, t) = (id::GOLD, id::COPPER, id::SILVER, id::ESTATE);
        let worlds = [(s, [k, c, t]), (c, [k, s, t])].map(|(held, top)| {
            let mut g = Game::new(&["Lookout", "Throne Room", "Village"]);
            g.arrange(P0, &[id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.next_turn();
            g.arrange(P1, &[id::THRONE_ROOM, id::LOOKOUT, held], &top, &[], &[id::DUCHY; 6]);
            g.show_top(P1, 1);
            g.action_phase();
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        let (worlds, reads) = stepped(worlds, P0, &[card(id::THRONE_ROOM), card(id::LOOKOUT), card(t)], 5);
        assert_eq!(verdict(&worlds[0], &worlds[1], P0, &reads), Ok(None));
        let (chance, _) = WorldChance::pair(P0, &mut Rng::new(5));
        let step = |s: &State, c| {
            let (x, _, shown, _) = world_step(s, &chance, card(c)).expect("P1 discards a card");
            (x, Read { answer: None, shown })
        };
        let [(a, ra), (b, rb)] = [step(&worlds[0], c), step(&worlds[1], k)];
        let on_deck = |s: &State| s.observe(P0).known(Zone::Deck(P1), k);
        assert_eq!((on_deck(&a), on_deck(&b)), (1, 0));
        let reads = [ra, rb];
        assert_eq!(verdict(&a, &b, P0, &reads), Ok(Some(Apart::Observed)));

        let mut leaked = a;
        let deck = &mut leaked.zones.own[P1.index()].deck;
        let gold = deck.cells[..deck.len as usize].iter().position(|c| c.card().is_some_and(|(_, seen)| seen.by(P0)));
        let silver = a.slot_of(s).expect("a card of the game");
        deck.cells[gold.expect("the known card")] = Cell::known(silver, Seen::BOTH);
        assert!(verdict(&leaked, &b, P0, &reads).is_err(), "no Silver was known, and none left the other deck");
    }

    /// Where the worlds offer the other player different choices, the pair takes two that the viewer
    /// reads alike but for the engine's marks. P1 puts a card of its hand onto the deck (Artisan),
    /// one it holds in one world only: were it marked for P0, the pair would have to fail, not to
    /// go on with the card both worlds hold.
    #[test]
    fn a_hidden_choice_is_not_steered_by_the_marks_it_leaves() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let (x, y, both) = (id::GOLD, id::ESTATE, id::COPPER);
        let worlds = [(x, y), (y, x)].map(|(held, under)| {
            let mut g = Game::new(&["Artisan", "Village"]);
            g.arrange(P0, &[id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.next_turn();
            g.arrange(P1, &[id::ARTISAN, held, both], &[id::COPPER, id::COPPER, under], &[], &[]);
            g.action_phase();
            g.play(id::ARTISAN);
            g.play(id::SILVER);
            // The kit arranges cards through the deck; P0 has seen none of them.
            let o = &mut g.s.zones.own[P1.index()];
            o.hand_seen = Counts::default();
            for cell in &mut o.deck.cells[..o.deck.len as usize] {
                let (k, _) = cell.card().expect("an arranged card");
                *cell = Cell::known(k, Seen::only(P1));
            }
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        assert_eq!(kind_name(&worlds[0].decision().expect("Artisan asks")), "Artisan/1");
        let mut r = TwoWorlds::default();
        for i in 0..16 {
            let mut agent = Rng::new(i);
            let chances = WorldChance::pair(P0, &mut agent);
            let pair = Pair { i, worlds, chances, viewer: P0, pick: Agent::Uniform, script: Vec::new() };
            step_both(pair, &mut agent, &mut r);
        }
        assert!(r.own_choices >= 16 && r.clean(), "{r}");
    }

    /// Pair 1141 of `obscheck 0 0 3000 5150 1000 47`. P0 plays a Reckless Sea Chart with Throne
    /// Room: four times it draws a card and turns up the next, a Throne Room into the hand. Both
    /// worlds end with the same marks in the hand, but P1 had seen the card drawn last on the deck in
    /// world B alone. No frame holds that card, and which card of the hand came last is history.
    #[test]
    fn who_saw_the_card_drawn_last_is_history_once_no_frame_holds_it() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let (c, e, t) = (id::COPPER, id::ESTATE, id::THRONE_ROOM);
        let worlds = [[c, c, c, t, e, c], [e, t, c, c, c, c]].map(|top| {
            let mut g = Game::traits(&["Throne Room", "Sea Chart"], &[], &[("Reckless", "Sea Chart")]);
            g.arrange(P0, &[t, id::SEA_CHART], &top, &[], &[]);
            g.action_phase();
            g.s
        });
        assert_eq!(worlds[0].observe(P1), worlds[1].observe(P1), "P1 cannot tell the worlds apart before");
        let ([a, b], reads) = stepped(worlds, P1, &[card(t), card(id::SEA_CHART)], 5);
        let marks = [&a, &b].map(|s| s.zones.own[P0.index()].drawn_seen.by(P1));
        assert_eq!(marks, [false, true]);
        assert_eq!(verdict(&a, &b, P1, &reads), Ok(None));
    }

    /// While Library's frame holds the card just drawn, a wrong mark of who saw it fails the pair:
    /// P0 marked for a card it did not see, in both worlds (the card then shows) or in one.
    #[test]
    fn a_wrong_mark_on_the_card_drawn_last_fails_the_pair() {
        use crate::selfcheck::kit::{Game, P0, P1};
        let worlds = [[id::VILLAGE, id::SMITHY], [id::SMITHY, id::VILLAGE]].map(|[drawn, under]| {
            let mut g = Game::new(&["Library", "Village", "Smithy"]);
            g.next_turn();
            let c = id::COPPER;
            g.arrange(P1, &[id::LIBRARY, c, c, c, c], &[drawn, c, c, c, under], &[], &[]);
            g.action_phase();
            g.play(id::LIBRARY);
            assert_eq!(kind_name(&g.s.decision().expect("Library asks")), "Library/2");
            g.s
        });
        let run = |marked: [bool; 2]| {
            let mut worlds = worlds;
            for (s, marked) in worlds.iter_mut().zip(marked) {
                assert!(!s.zones.own[P1.index()].drawn_seen.by(P0));
                if marked {
                    s.zones.own[P1.index()].drawn_seen = Seen::BOTH;
                }
            }
            let mut agent = Rng::new(3);
            let chances = WorldChance::pair(P0, &mut agent);
            let mut r = TwoWorlds::default();
            let script = vec![Choice::Stop];
            step_both(Pair { i: 0, worlds, chances, viewer: P0, pick: Agent::Uniform, script }, &mut agent, &mut r);
            r
        };
        let clean = run([false; 2]);
        assert!(clean.clean() && clean.compared > 0, "{clean}");
        for marked in [[true, true], [true, false], [false, true]] {
            assert!(!run(marked).clean(), "{marked:?}");
        }
    }

    /// The verdict of P0 after P1 answers `script` in both worlds, which differ in one card of P1's
    /// deck and hand, and in which P0 knows the card at position `known` of P1's deck.
    fn one_of_two_leaves(
        kingdom: &[&str],
        play: CardId,
        decks: [(&[CardId], CardId); 2],
        known: usize,
        script: &[Choice],
    ) -> ([State; 2], Result<Option<Apart>, &'static str>) {
        use crate::selfcheck::kit::{Game, P0, P1};
        let worlds = decks.map(|(top, held)| {
            let mut g = Game::new(kingdom);
            if kingdom.contains(&"Druid") {
                g.deal_boons([id::THE_SUNS_GIFT, id::THE_SEAS_GIFT, id::THE_FIELDS_GIFT]);
            }
            g.arrange(P0, &[id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.next_turn();
            g.arrange(P1, &[play, held], top, &[], &[]);
            let deck = &mut g.s.zones.own[P1.index()].deck;
            let cell = &mut deck.cells[deck.len as usize - 1 - known];
            *cell = Cell::known(cell.card().expect("an arranged card").0, Seen::BOTH);
            g.action_phase();
            g.s
        });
        assert_eq!(worlds[0].observe(P0), worlds[1].observe(P0), "P0 cannot tell the worlds apart before");
        let (before, reads) = stepped(worlds, P0, &script[..script.len() - 1], 5);
        assert_eq!(verdict(&before[0], &before[1], P0, &reads), Ok(None));
        let (worlds, reads) = stepped(before, P0, &script[script.len() - 1..], 5);
        let verdict = verdict(&worlds[0], &worlds[1], P0, &reads);
        (worlds, verdict)
    }

    /// P0 knows one Gold among the cards P1 looks at with Lookout, and P1 trashes a Gold. World A
    /// holds a second one: P0 does not see which of the two left, nor from where, so its mark goes in
    /// both worlds. A mark left on the second Gold fails the pair. Where a card of another kind
    /// leaves, P0 still knows the Gold, wherever that card lay.
    #[test]
    fn a_looked_at_card_that_leaves_takes_the_mark_of_its_kind_from_lookout() {
        use crate::selfcheck::kit::{card, P0, P1};
        let (k, x, e, d) = (id::GOLD, id::SILVER, id::ESTATE, id::DUCHY);
        let on_deck = |s: &State| s.observe(P0).known(Zone::Deck(P1), k);
        let run = |a: [CardId; 4], b: [CardId; 4], held: [CardId; 2], gone: &[CardId]| {
            let script: Vec<Choice> = std::iter::once(&id::LOOKOUT).chain(gone).map(|&c| card(c)).collect();
            one_of_two_leaves(&["Lookout", "Village"], id::LOOKOUT, [(&a, held[0]), (&b, held[1])], 1, &script)
        };
        let (mut worlds, end) = run([k, k, e, d], [x, k, e, d], [x, k], &[k]);
        assert_eq!((end, worlds.map(|s| on_deck(&s))), (Ok(None), [0, 0]));
        let gold = worlds[1].slot_of(k).expect("a card of the game");
        let deck = &mut worlds[0].zones.own[P1.index()].deck;
        let left = deck.cells.iter_mut().find(|c| c.card().is_some_and(|(c, _)| c == gold)).expect("the second Gold");
        *left = Cell::known(gold, Seen::BOTH);
        assert!(verdict(&worlds[0], &worlds[1], P0, &[Read::default(), Read::default()]).is_err(), "a leaked mark");

        // P1 trashes the second Gold in world A and a Silver in world B: P0 sees which kind left, and
        // keeps its mark in B alone.
        let (worlds, _) = run([k, k, e, d], [x, k, e, d], [x, k], &[]);
        let (chance, _) = WorldChance::pair(P0, &mut Rng::new(5));
        let [(a, ra), (b, rb)] = [(0, k), (1, x)].map(|(i, c): (usize, CardId)| {
            let (s, _, shown, _) = world_step(&worlds[i], &chance, card(c)).expect("P1 trashes a card");
            (s, Read { answer: None, shown })
        });
        assert_eq!((on_deck(&a), on_deck(&b)), (0, 1));
        assert!(known_card_left([&a, &b], P0, [&ra, &rb]), "a Gold that left explains the mark that went");
        assert_eq!(verdict(&a, &b, P0, &[ra, rb]), Ok(Some(Apart::Observed)));

        let (worlds, end) = run([e, k, x, d], [x, k, e, d], [d, d], &[e]);
        assert_eq!((end, worlds.map(|s| on_deck(&s))), (Ok(None), [1, 1]), "the place of the Estate");
        let (worlds, end) = run([e, k, x, d], [x, k, e, d], [d, d], &[e, x]);
        assert_eq!((end, worlds.map(|s| on_deck(&s))), (Ok(None), [1, 1]), "the Gold is what is left");
    }

    /// The same with The Sun's Gift on a deck of two cards, one of them discarded.
    #[test]
    fn a_looked_at_card_that_leaves_takes_the_mark_of_its_kind_from_the_sun_s_gift() {
        use crate::selfcheck::kit::{card, P0, P1};
        let (k, x) = (id::SILVER, id::GOLD);
        let script = [card(id::DRUID), card(id::THE_SUNS_GIFT), card(k), Choice::Stop];
        let decks: [(&[CardId], CardId); 2] = [(&[k, k], x), (&[x, k], k)];
        let (worlds, end) = one_of_two_leaves(&["Druid", "Village"], id::DRUID, decks, 1, &script);
        assert_eq!(end, Ok(None));
        assert_eq!(worlds.map(|s| s.observe(P0).known(Zone::Deck(P1), k)), [0, 0]);
    }
}
